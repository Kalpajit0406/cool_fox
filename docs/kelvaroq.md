# Kelvaroq ports — 8a shipped, 8b design-read only

Origin: `stellarr-studio/kelvaroq`, GPL-3.0-or-later, read 2026-11-30 at
commit `6fdf85a5f99d09cf4eb9e5ac6e9fe2f41e178817` (58 commits; the draft
plan's `92606ea` is stale). Patch inventory verified at that commit:
`native/patches/` holds 61 files, `0000`–`0064` (missing 0003, 0007,
0008, 0011). All kelvaroq numbers below are the author's, unreproduced
on the Dell.

## 8a — shipped: async present (ported)

One mechanism ported: **async present, at most two frames ahead**
(patches `0046-async-present-frame-waits.patch` and
`0048-async-present-default.patch`, read in full).

- New module `crates/victory-gpu/src/async_present.rs`: the
  `VICTORY_ASYNC_PRESENT` switch (opt-in, exactly `"1"`, off by
  default), the `VICTORY_FRAMES_AHEAD` depth cap (default 2, clamped
  1..=8), and the `FrameLimit` / `FrameSlot` slot type (a slot belongs to
  both the queued present and its GPU flight; the last owner returns it;
  a change of presenting queue drains older frames so display order
  holds across queues). Two unit tests ported from patch 0046.
- Kelvaroq's measured effect (heavy prologue, RTX 5080, 300 s each,
  same save): title time in the present call 0.1 ms/frame; median heavy
  frame 115.5 → 108.5 ms, p95 568 → 262 ms.
- Deliberate difference from kelvaroq: patch 0048 flipped the switch to
  on-by-default. This fork does **not** take that flip — new behaviour
  stays default-off.
- Wiring: `~/workspace/cool_fox_impl/integration-kelvaroq-async-present.patch`
  (behind-lane cap swap; the switch is consulted where `behind::on()` is
  visible). The flight-ownership half (holding the `FrameSlot` in the
  host flight until the GPU flight lands) and the fence null-event wait
  still wait — they need `host.rs` / `fence.rs` edits and the
  `frame_wait` timing module, none of which this group owns. See the
  patch file and the module docs for the exact deferred list.
- Context: cool_fox's behind lane (`queue/behind.rs`) already queues
  presents and returns from the title's present once at most
  `VICTORY_SUBMIT_FRAMES` presents (default 1) are queued. This port
  supplies the kelvaroq depth rule (default 2) and the slot type; it does
  not replace the lane.

## 8a — shipped, NOT ported (one line each, with the reason)

- **Descriptor translate-on-write** (`0055-descriptors.patch`, 46,817
  bytes; kelvaroq README: per-heavy-frame work ~18 s → ~60 ms, 121M
  descriptor rows checked with zero errors): the patch is written
  against victory-fork descriptor internals and needs a census of
  cool_fox's own per-frame descriptor-scan cost first. No census exists
  yet; porting blind would be speculative code.
- **Amplification mesh draws** (`0041-mesh-launch-wide-hash.patch`,
  79,965 bytes; README: median heavy frame −40% together with the
  clamp-merge counters): a mesh-shader path; cool_fox's mesh story is a
  separate workstream. Not attempted here.
- **GetWriteWatch-once** (`0045-watch-reservation.patch`), **lazy
  remap** (`0062-remap.patch`), **ReBAR copies**
  (`0039-rebar-copies.patch`), **staging slice**
  (`0015-texture-stage-budget.patch`): read the names only from the
  inventory listing; not read in full, not ported. Candidates for later
  items, each needing its own source read and Dell census.

## 8b — unified memory layer: design-read only, DO NOT implement

- `0063-uma.patch` (85,777 bytes) **is present** in the public tree at
  `6fdf85a` — verified from the patch inventory listing. That corrects
  the validation-C note that its presence was unverified, but it does
  not change the plan: the README still says the layer is "in testing"
  and "goes public as soon as its build is stable and clean", and the
  item stays design-read only.
- What the README claims for it (author's numbers, unreproduced):
  per-frame copied memory "over 100 MB → under 8 MB" in the first
  scenes; GPU found ~64M of 115M lookups directly in game memory in a
  live test; GPU-side frame cost 22 ms with data in VRAM vs ~140
  ms/frame copy loop on the same machine.
- Why it is not ported: it is D3D12-native (`OpenExistingHeapFromFileMapping`
  / `CreatePlacedResource` + per-page directory + copy-only-fallback
  pages). The cool_fox analogue would be `VK_EXT_external_memory_host`,
  and the sparse-binding legality for that path is still unverified from
  the Pink round-3 work. Porting the pattern needs a source read of the
  patch plus that legality answer first — neither is this item.
- `documentation.md` (French, repo root) is the design doc for the
  layer; translate its memory-layer section before any port design.
