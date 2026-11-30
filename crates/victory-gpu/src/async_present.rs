//! Async present (Kelvaroq 8a, one mechanism): let the title record the
//! next frame while the worker prepares this one, with at most two frames
//! ahead.
//!
//! Origin: `stellarr-studio/kelvaroq`, GPL-3.0-or-later, patches
//! `0046-async-present-frame-waits.patch` and
//! `0048-async-present-default.patch` at commit
//! `6fdf85a5f99d09cf4eb9e5ac6e9fe2f41e178817` (58 commits; the plan's
//! `92606ea` is stale). Read from the public tree 2026-11-30; the patch
//! inventory (`native/patches/`, 61 files, `0000`–`0064`) was listed from
//! the same commit. Kelvaroq's own numbers, unreproduced on the Dell
//! (heavy prologue, RTX 5080, 300 s each, same save): the title's time in
//! the present call fell to 0.1 ms a frame; median heavy frame 115.5 ->
//! 108.5 ms, p95 568 -> 262 ms. The submitting thread is then the frame's
//! critical path.
//!
//! What is ported here, exactly as in patch 0046:
//!
//! - [`on`]: the switch. Kelvaroq 0046 gates on `VICTORY_ASYNC_PRESENT`
//!   exactly `"1"` **and** the async-submit lane (`behind()`) **and**
//!   `host::late_free_present()`. This module keeps the first and third
//!   conjuncts; the second is evaluated at the call site (`queue.rs` /
//!   `queue/behind.rs`), where `behind::on()` is visible — `behind` is a
//!   private module of `queue`, so this module cannot name it. Patch 0048
//!   later flipped the switch to on-by-default; this fork does **not**
//!   take that flip — new behaviour here stays default-off, per the fork's
//!   hard constraints.
//! - [`frames_ahead`]: the depth cap. Two queued or running presents by
//!   default; `VICTORY_FRAMES_AHEAD` overrides it, clamped to 1..=8. A
//!   finite maximum also bounds the number of retained back-buffer copies
//!   for a mistyped limit.
//! - [`FrameLimit`] / [`FrameSlot`]: the slot. A slot belongs to both the
//!   queued present and its GPU flight; the last owner returns it,
//!   including on errors. A change of presenting queue drains older frames
//!   so display order holds across queues as well. `enter` waits on a
//!   condvar until the presenting queue owns the line with room, or the
//!   line is empty.
//!
//! What is deliberately NOT ported from patch 0046 (2,648 lines), and why:
//!
//! - The `frame_wait` timing module (new file in 0046, 208 lines: per-call
//!   and per-worker wall-time clocks, `Call`/`Stage` enums, the per-frame
//!   `line()` report). It is instrumentation, not the mechanism, and it
//!   threads through `fence.rs`, `host.rs` and `queue.rs` at a dozen call
//!   sites this fork does not own. A Dell A/B can measure the mechanism
//!   from the existing per-frame lines instead.
//! - The fence null-event wait (0046's `fence.rs` hunk): when async
//!   present is on, a title wait on a fence with a null event waits on a
//!   private auto-reset event with a 4 ms poll instead of returning
//!   `E_NOTIMPL`. It calls `frame_wait::time(Call::FenceLanding)`, so it
//!   cannot land without the timing module. Until it does, a title that
//!   waits on a null-event fence while presents run ahead gets the
//!   existing behaviour (settle + 250 ms `WaitOnAddress` loop, then
//!   `E_NOTIMPL` on timeout).
//! - The flight-ownership half: 0046 keeps the `FrameSlot` in the host
//!   flight (`host.rs` `Flight._frame`) and shows through
//!   `PresentSource::Queued` instead of `PresentSource::Immediate`. That
//!   is the half that makes "held until the GPU flight lands" true rather
//!   than "held until the present is sent", and it needs `host.rs` edits.
//!   See `~/workspace/cool_fox_impl/integration-kelvaroq-async-present.patch`
//!   for the wiring that can land now and what still waits.
//!
//! Relationship to what cool_fox already has: the behind lane
//! (`queue/behind.rs`) already queues presents and lets the title's
//! present return once at most `VICTORY_SUBMIT_FRAMES` presents (default
//! 1) are queued (`LANE.wait_presents(frames_most())`). This module does
//! not replace that lane; it supplies the kelvaroq depth rule (default 2,
//! clamped 1..=8) and the slot type the flight-ownership half will use,
//! behind a switch that is off by default. When the switch is on, the
//! behind-lane cap swap is wired and live (`queue/behind.rs` calls `on()`
//! and `frames_ahead()`); with the switch off, `frames_ahead()` is never
//! consulted and behaviour is unchanged.

// The behind-lane cap swap is wired (`queue/behind.rs` calls `on()` /
// `frames_ahead()` when `VICTORY_ASYNC_PRESENT=1`). The allow stays only
// because `FrameLimit`/`FrameSlot` still await the flight-ownership step
// and would trip `dead_code` under CI's `-D warnings` until then.
#![allow(dead_code)]

use std::sync::{Condvar, Mutex, OnceLock};

/// Whether async present is on: `VICTORY_ASYNC_PRESENT` exactly `"1"`
/// (opt-in; off by default) and presents already sent ahead
/// (`crate::host::late_free_present()`). The third kelvaroq conjunct —
/// the async-submit lane — is evaluated at the call site, where
/// `behind::on()` is visible; see the module docs.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("VICTORY_ASYNC_PRESENT").is_some_and(|v| v == "1")
            && crate::host::late_free_present();
        if on {
            tracing::info!(
                frames_ahead = frames_ahead(),
                "presents run behind the lists on their queue (VICTORY_ASYNC_PRESENT=1)"
            );
        }
        on
    })
}

/// Two queued or running presents by default. A finite maximum also
/// bounds the number of retained back-buffer copies for a mistyped limit.
///
/// Kelvaroq 0046, verbatim except for the factored [`limit_from`] seam
/// (pure, so the clamping is unit-testable without touching the env).
pub(crate) fn frames_ahead() -> usize {
    static LIMIT: OnceLock<usize> = OnceLock::new();
    *LIMIT.get_or_init(|| limit_from(std::env::var("VICTORY_FRAMES_AHEAD").ok().as_deref()))
}

/// The `VICTORY_FRAMES_AHEAD` reading: parse, default 2, clamp 1..=8.
/// Unset, unparseable, and out-of-range values all land inside the clamp.
fn limit_from(value: Option<&str>) -> usize {
    value.and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(2).clamp(1, 8)
}

/// A lock, poison-tolerant like `queue::lock`: a poisoned mutex still
/// hands its value over rather than panicking the presenting thread.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A slot belongs to both the queued present and its GPU flight. The last
/// owner returns it, including on errors. A change of presenting queue
/// drains older frames so display order holds across queues as well.
///
/// Kelvaroq 0046, verbatim except that the `frame_wait::time(Call::Pacing)`
/// timer around the condvar wait is dropped: there is no `frame_wait`
/// module in this tree (see the module docs).
#[derive(Default)]
pub(crate) struct FrameLimit {
    /// Presenting queue, number of slots.
    active: Mutex<(usize, usize)>,
    changed: Condvar,
}

/// One taken slot. Dropping it returns it and wakes the next presenter.
pub(crate) struct FrameSlot<'a>(&'a FrameLimit);

impl FrameLimit {
    /// Take a slot for `queue`, at most `limit` slots for that queue.
    /// Blocks until the line is empty or the queue owns it with room.
    pub(crate) fn enter(&self, queue: usize, limit: usize) -> FrameSlot<'_> {
        let mut active = lock(&self.active);
        let available = |&(owner, count): &(usize, usize)| count == 0 || (owner == queue && count < limit);
        if !available(&active) {
            active = self.changed.wait_while(active, |state| !available(state)).unwrap_or_else(|e| e.into_inner());
        }
        *active = (queue, active.1 + 1);
        FrameSlot(self)
    }
}

impl Drop for FrameSlot<'_> {
    fn drop(&mut self) {
        lock(&self.0.active).1 -= 1;
        self.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_ahead_defaults_to_two_and_clamps() {
        assert_eq!(limit_from(None), 2);
        assert_eq!(limit_from(Some("2")), 2);
        assert_eq!(limit_from(Some("1")), 1);
        assert_eq!(limit_from(Some("8")), 8);
        assert_eq!(limit_from(Some("0")), 1);
        assert_eq!(limit_from(Some("9")), 8);
        assert_eq!(limit_from(Some("64")), 8);
        assert_eq!(limit_from(Some(" 3 ")), 3);
        assert_eq!(limit_from(Some("wide")), 2);
        assert_eq!(limit_from(Some("")), 2);
    }

    #[test]
    fn a_frame_slot_stays_taken_until_its_gpu_owner_leaves() {
        // Kelvaroq 0046's test, verbatim in shape: the first slot is held
        // twice (the queued present and its GPU flight, as two `Arc`s
        // would be in the wiring); a third `enter` blocks until the flight
        // owner drops its hold.
        use std::sync::mpsc::{channel, RecvTimeoutError};
        use std::sync::Arc;
        use std::time::Duration;

        let limit = FrameLimit::default();
        let first = Arc::new(limit.enter(1, 2));
        let on_card = first.clone();
        let second = limit.enter(1, 2);
        drop(first);

        std::thread::scope(|scope| {
            let (trying, tried) = channel();
            let (entered, entry) = channel();
            let limit = &limit;
            scope.spawn(move || {
                trying.send(()).unwrap();
                let _third = limit.enter(1, 2);
                entered.send(()).unwrap();
            });
            tried.recv().unwrap();
            assert_eq!(entry.recv_timeout(Duration::from_millis(20)), Err(RecvTimeoutError::Timeout));
            drop(on_card);
            entry.recv_timeout(Duration::from_secs(2)).unwrap();
        });

        assert_eq!(*lock(&limit.active), (1, 1));
        drop(second);
        assert_eq!(*lock(&limit.active), (1, 0));
    }

    #[test]
    fn a_new_queue_drains_the_old_one_first() {
        let limit = FrameLimit::default();
        let first = limit.enter(1, 2);
        let second = limit.enter(1, 2);
        // Queue 2 cannot enter while queue 1 holds both slots, even though
        // the limit is 2: a change of presenting queue drains older frames.
        let changed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = changed.clone();
        std::thread::scope(|scope| {
            let limit = &limit;
            scope.spawn(move || {
                let _third = limit.enter(2, 2);
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            std::thread::sleep(std::time::Duration::from_millis(20));
            assert!(!changed.load(std::sync::atomic::Ordering::Relaxed));
            drop(second);
            drop(first);
        });
        assert!(changed.load(std::sync::atomic::Ordering::Relaxed));
    }
}
