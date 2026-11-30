# cool_fox fork — delta vs upstream

Base: `DoubleGhosty/cool_fox` @ `6ec6bb89` (992 commits; HEAD verified
still `6ec6bb89` as of the 2026-11-29 20:36 UTC crawl, validation D §5).
Fork target: `Kalpajit0406/cool_fox`, branch `main`, GPL-3.0-or-later,
attribution preserved.

Scope of this document: what this fork changed relative to upstream,
per validated-plan item, and what is deliberately left as
already-present, Dell-gated, or not done. The plan is
`~/workspace/cool_fox_impl/VALIDATED_PLAN.md`; validation reports are
`~/workspace/cool_fox_impl/validation/{A,B,C,D}-*.md`. Implementation
detail (file, lines, why, verification) lives in
`~/workspace/cool_fox_impl/IMPLEMENTATION_REPORT.md`.

**Tree diff, verified by SHA-256 against the pristine manifest
(`~/workspace/cool_fox_impl/manifest_files.json`, 288 files): 14 files
modified, 7 files added, 0 removed (295 files total).** No other tree
file differs from upstream.

## Per-item status (validated-plan items 1–14)

| # | Item | Status | What happened |
|---|---|---|---|
| 1 | 6 GB profile (`CARD_BUFFERS_MB=384`, `MIN_KB=4096` kept, Series S) | **Done** | New `Play-VIctory-6GB.cmd` (74 lines, CRLF), modelled on the 4 GB launcher; README launcher-table row added. No PowerShell invocation; `-SkipRayWork` stays a `scripts\play.ps1` switch, not in the launcher. `VICTORY_CARD_ROOM_FOR_TARGETS_MB` is a Dell measurement task — no number baked in. |
| 2 | FFX div-by-zero guard (Series S) | **Done** | `resolution.rs` + `run.rs`: `console` passed into `apply_asked()`; on Series S, FFX scale < 2/3 or output ≠ 1920×1080 is refused (skip + warn), never clamped. Own-upscaler scale (`VICTORY_RENDER_SCALE`) is a different path and is not guarded. |
| 3 | Fingerprint unification + test | **Done** | `shader_cache.rs` / `victory-gpu/build.rs` / `victory-shader/build.rs`: the auto-generated `VICTORY_SHADER_SWITCHES` list (47 names) now feeds the live key in `build_fixed()`; 15 previously-unkeyed switches join the key, 10 are covered in another form, and a new test asserts every switch is in the live key. **Keys change once** (one-time full re-translation; translations themselves are unchanged). `translation_fingerprint()` deliberately still has no call site — its coverage is now redundant with the live key, and merging it would add non-translation inputs (feature flag, `debug_assertions`, a second source hash). |
| 4 | `slow_limit()` fix | **Done** | `pipeline/make.rs`: the slow-queue cap now respects the `VICTORY_PIPELINE_WORKERS` override and the limited-RAM worker reduction. On the Dell the cap is unchanged (2 either way); it only changes when an override or the limited-RAM reduction is active. Cap stays early-lane-only; requested pipelines still bypass it. |
| 5 | Child-process warm hygiene (`SLOW_MS`) | **Done** | The duplicated `SLOW_MS` (u64 in `pipeline/library.rs`, f64 in `apps/victory/src/warm.rs`) is unified to the single `u64 = 1000` definition in `library.rs`, re-exported through `pipeline.rs` → `victory-hle`; warm converts once at its use site. Warm itself (40/child, 180 s hang threshold, `warm-bad.txt`, fingerprint-scoped `refused-pipelines.txt`) was already in upstream. |
| 6 | Buffer-admission policy | **Already present in upstream — no code** | Logical-vs-padded test, 1/8 reserve capped at 64 MiB for ≥16 MiB buffers, lock release before the driver call are all implemented in upstream `shadow.rs:346-360, 503-507, 557-578` and documented in `docs/buffer-admission-performance.md`. Re-scoped to a Dell measurement: does the ~20.1 MiB upscaler scratch land GPU-local under the 6 GB profile (`MIN_KB=4096`, MB=384 → 48 MiB reserve)? See the checklist below. |
| 7 | Upload-ahead numbers | **Already present in upstream — no code** | 96 MiB in flight, 32 MiB on limited RAM, 16 MiB / 64 textures per batch, 2 s drain, 1 s list-wait are upstream's current values (`texture/ahead.rs`). The Dell (24 GB ≤ 32 GiB) is the limited-RAM case, so 32 MiB is the number. The two unnamed gates (flags `& 0x7`, `grown`, `holds`, `host_wrote`, alias) are recorded in validation C §1.2 for any future port. |
| 8 | Kelvaroq ports | **Done in part (8a, one mechanism); 8b design-read only** | Async present (≤2 frames ahead) ported from patches 0046/0048 at kelvaroq `6fdf85a` — new module `crates/victory-gpu/src/async_present.rs`, wired into the behind lane by the applied integration patch. Default-off (kelvaroq's 0048 default-on flip was NOT taken). See "Kelvaroq 8a/8b split" below for what was not ported. |
| 9 | DLSS / NGX identity + Streamline fetcher | **Done as identity + fetcher + docs; NOT wired** | Fresh per-fork UUID (below), `application_id = 0`, `engine = eCustom`, OTA off (both bits), canonical `kBufferTypeMotionVectors = 1`; new module `crates/victory-gpu/src/dlss.rs`, fetcher `scripts/get-streamline-sdk.ps1`, docs in `docs/dlss.md` + a README subsection. There is **no `slInit` call site** and no Streamline headers/DLLs in the tree; `VICTORY_DLSS=1` changes nothing today. DLSS SR only; frame generation stays out (RTX 40+ only). |
| 10 | Residency (7900XTX / Belobug / DexNom) | **Inventory done; no new mechanism in code — Dell-gated** | The §7 inventory (`PINK_MEMORY_PLAN.md` §7 vs the tree): texpool-equivalent, GPU_UPLOAD gates (80%, stricter than Belobug's 85%), `room()` budgets, and CREATE_NOT_RESIDENT + MakeResident + fence wait are already present; staging budget + LRU evict (partial — pool exists, no byte budget, no evict), adaptive mip cap (absent), and sparse tile-pool byte cap (partial — pool exists, no named cap) are Dell-gated. Highest-value candidate after a Dell run: adaptive mip cap, behind a default-off flag. The 7900XTX and Belobug repos are 404 since 2026-11-27; only the `PINK_MEMORY_PLAN.md` §7 summaries survive as their record. |
| 11 | Port 6 (guard-lock sharing) | **Already present in upstream — Dell-gated** | Implemented in upstream `watch.rs`; code default is OFF, all four launchers turn it on (the 6 GB launcher does too). No code change in the fork. Dell runs must assert the env is set (see checklist). `VICTORY_GUARD_HOT` measured worse (run guard-6: 45.6 → 47.8 ms/frame) and stays off. |
| 12 | Frame pacer | **Already present in upstream — no code** | The pacing-clock rules are cool_fox's own code (`gpu/frame.rs`: absolute ticks, late-wait return-at-once, one tick per event kind). The title-code patch half does NOT port (title-code patching — a new capability, out of scope). Note the coupling: one env var, `VICTORY_FRAME_INTERVAL_MS`, drives both the GPU clock and the title rate; `VICTORY_TITLE_FPS=off` is the only decoupling. Without the SimRate site the game runs at double speed at 60 fps. |
| 13 | Exact float rewrites | **Already present in upstream — no code** | `TRANSLATOR_VERSION 8`, `MINMAX_NONZERO`, `MED3_CLAMP` are already in cool_fox (absorbed from VIctory-NVIDIA). The SPIR-V re-proof is a Pink concern, not a fork concern: core SPIR-V has no `OpFMin`/`OpFMax` — float min/max are `GLSL.std.450` `FMin`/`FMax`/`NMin`/`NMax`; only the N-variants match DXIL on NaN, and they disagree with DXIL on signed zero for min. |
| 14 | OOM / commit-reserve handling | **Already extensive in upstream; diagnostic done; re-ask Dell-gated; two gaps known-open** | `residency.rs` (commit sampling ≤32 ms, upload/growth reserves, 500 ms post-`E_OUTOFMEMORY` gate, pressure hysteresis, `critical_commit()` <1,536 MiB), pool 500 ms growth backoff, `resource::room()` 90% VRAM line, and idle sweeps all already exist. New in this fork: quota-refused card copies are now counted (`CARD_QUOTA_REFUSED`) and logged with the same sampling as VRAM refusals, so a Dell run can show whether quota refusals are the ones later headroom would have admitted. The bounded re-ask itself is Dell-gated (it needs a refused-set, a hot-path second-chance check, and retrofitting a card side onto a live `Shadow` — unverifiable without a build/run). Known-open, no code: no `evict` anywhere in `victory-gpu` (zero hits), and no handler for a Rust allocation abort itself (bug journal: Rust aborted on a 786,432-byte allocation, site unidentified). Commit reserves were **not** re-tuned — they were already lowered once for commit-gate starvation. |

## Port 7 numbering note

Port 7 (journal sharding + heap-sync rounds, `VICTORY_PORT_JOURNAL`) is
implemented in cool_fox and listed as on in the README ports table, but
the draft enhancement plan had no standalone item for it — it is not
item 10 (residency) and not item 11 (Port 6). No code was needed in the
fork; it rides with the launchers (on in all four, including the new
6 GB launcher). Its precondition differs from item 10's: a submit-lane
census (descriptor-record waits vs journal-lock waits), not a residency
census. Do not let it ride silently inside item 10's residency bucket.

Defaults correction (applies to items 7, 10, 11 and Port 7): Ports 6/7
and upload-ahead are **off by default in code** and **on in the
launchers**. Any Dell run that bypasses the launcher (direct exe
invocation, a test harness) silently runs with all three off.

## Dispositions of items 6 / 7 / 11 / 12 / 13 / 14 (summary)

- **6, 7, 12, 13 — already present, no code written.** Each was written
  in the draft plan as if it were a port into cool_fox; validation
  against the tree showed the mechanism already lives in cool_fox.
  The work for 6 and 7 is Dell verification/measurement; for 12 and 13
  the remaining work belongs to Pink, not this fork.
- **11 — already present, Dell-gated.** No code; the fork's obligation
  is the env assertion in the Dell run checklist.
- **14 — already extensive; one diagnostic added, rest Dell-gated or
  known-open.** The quota-refusal counter + log line is the only new
  code; the bounded re-ask, LRU eviction, and the Rust alloc-abort
  handler are explicitly not implemented, for the reasons in the table
  above and in `IMPLEMENTATION_REPORT.md`.

## Bug-journal warnings carried forward

From upstream `docs/bug-journal.md` (2026-11-25) and validation A §4 —
these bind the fork's Dell work, not just upstream's:

1. **Alias/bake widening is a known regression path.** The alias-flood
   experiment (propagating aliased view maps/unmaps into `REMAPPED` +
   widening bake lookahead) caused 2–4 GiB bake-pass truncations on
   frames 1368–1369 and was reverted the same day. Treat frames
   1368–1369 as the negative control for any bake/alias work.
2. **`VICTORY_WAVE_WIDE` stays off — TDR risk.** Kept off deliberately
   (loop-widening TDR). Items 3 and 13 must not flip it as a side
   effect; the fingerprint audit treats `WAVE_WIDE=0` as a first-class
   key member (the cache-poisoning bug is why the explicit switch list
   exists).
3. **Comparison discipline.** Early comparisons that stopped processes
   at different frames "cannot quantify memory savings". Every Dell A/B
   needs the same save, same warm cache, same ≥1,000-draws interval
   threshold, and the same stop rule — or the numbers are directional
   at best.
4. **Replay cannot validate sparse/RT work.** Replay does not record
   reserved (tiled) resources or ray tracing. Items 8–10 validation
   must be live-run, not replay. Captures hang the card in replay
   (cause unknown — do not try).
5. **Release packaging constrains the launcher.** A shipped `.cmd`
   must not contain `powershell` (release.yml fails the build); the
   word `powershell` must not even appear in a launcher comment.
   `play.ps1` is not shipped — SkipRayWork stays out of the launcher.
6. **CI is clippy `-D warnings` on two builds** (plain and
   all-features, Windows) plus full tests. New code must be
   clippy-clean; warnings fail the build.
7. **Do not re-tune commit reserves blindly.** They were already
   lowered once to fix commit-gate starvation (256/512 MiB upload,
   256/1,024 MiB growth). Any threshold change needs a Dell A/B with
   commit headroom logged.
8. **SkipRayWork figure: use 73 ms, not 67 ms.** The README's "128 ms
   to 67 ms" and `scripts/play.ps1`'s "73 of 128 ms" disagree; 73 ms
   is the better-grounded figure (128 − 73 = 55, not 67).
9. **Toolchain is pinned, stable 1.98.1** (`rust-toolchain.toml`) —
   the unpinned-nightly concern from the illusion audit does not apply
   to this tree. Agility SDK 1.619.6 is what cool_fox already pins;
   irrelevant on the Win11 Dell, only the fetcher pattern transfers —
   and cool_fox's Agility fetcher does no SHA-256 check, a gap the new
   Streamline fetcher closes rather than copies.

## DLSS identity — fresh UUID

The fork's NGX `projectId` is a fresh self-generated UUID v4, minted
2026-11-30 for this fork only:

**`2a7196c2-cbe6-43ee-87ae-6bd500f9f898`**

Recorded in `crates/victory-gpu/src/dlss.rs` (`PROJECT_ID`) and in
`docs/dlss.md`. It is **not** VIctory-NVIDIA's UUID
(`6f0d7b2e-3a41-4c1e-9b57-2d8e4f1a9c30`) — that identity must never be
copied. Identity form: `applicationId = 0` + `engine = eCustom` +
`engineVersion = "cool_fox 0.1"` + the UUID above (Streamline
Programming Guide 2.14.16 §2.2.2 either/or rule). OTA-off clears both
`eAllowOTA (1<<3)` and `eLoadDownloadedPlugins (1<<6)` — both are on by
default. Canonical motion-vector constant:
`kBufferTypeMotionVectors = 1`; `kBufferTypeMvec` does exist in
Streamline 2.14.x guides (the Pink round-3 claim that it does not was
wrong) — treat it as an alias pending a header read, and use the
canonical name in new code.

## Kelvaroq 8a / 8b split

Origin: `stellarr-studio/kelvaroq`, GPL-3.0-or-later, read 2026-11-30 at
commit `6fdf85a5f99d09cf4eb9e5ac6e9fe2f41e178817` (58 commits). The
draft plan's `92606ea` (54 commits) is stale — do not cite it as
current. All kelvaroq headline numbers are the author's, unreproduced.

- **8a — shipped patches, source-readable. One mechanism ported:
  async present (≤2 frames ahead)**, from
  `0046-async-present-frame-waits.patch` and
  `0048-async-present-default.patch`. New module
  `crates/victory-gpu/src/async_present.rs` (`VICTORY_ASYNC_PRESENT`,
  opt-in, exactly `"1"`; `VICTORY_FRAMES_AHEAD`, default 2, clamped
  1..=8; `FrameLimit`/`FrameSlot` slot type), wired into the behind
  lane's `present()` (`queue/behind.rs`) by the applied integration
  patch. Deliberate differences from kelvaroq: the 0048 default-on
  flip was not taken, and the flight-ownership half, the fence
  null-event wait, and the `frame_wait` timing module are deferred
  (they need `host.rs` / `fence.rs` and a new timing module).
- **8a — not ported, with one-line reasons** (`docs/kelvaroq.md`):
  descriptor translate-on-write (`0055`, census-first — Pink's own
  descriptor-scan cost must be measured first); amplification mesh
  draws (`0041`, separate mesh workstream); GetWriteWatch-once
  (`0045`); lazy remap (`0062`); ReBAR copies (`0039`); staging slice
  (`0015`).
- **8b — UMA layer: design-read only, do not implement.** The README
  still gates it on stability ("in testing… goes public as soon as its
  build is stable and clean").
- **Corrected fact:** `0063-uma.patch` (85,777 bytes) **IS present in
  the public kelvaroq tree** at `6fdf85a` — verified by the patch
  inventory read. This corrects validation C's "presence unverified"
  note. It does **not** change the plan: presence of the patch file is
  not the same as the layer being public/stable, the README still gates
  it, and the D3D12-native mechanism
  (`OpenExistingHeapFromFileMapping` / `CreatePlacedResource` +
  per-page directory + copy-only-fallback pages) still needs the
  `VK_EXT_external_memory_host` sparse-binding legality answer before
  any port design. Design-read only stands.

## Dell run checklist

Target machine: Dell G15 5530, RTX 3050 6 GB VRAM / 24 GB RAM,
Windows 11. First run is the **6 GB profile** (`Play-VIctory-6GB.cmd`).

### Before the first run

- [ ] Build from this tree on the Dell (Windows CI is the gate:
  clippy `-D warnings` plain + all-features, full tests). No build
  has been run anywhere yet — no Rust toolchain exists on this VM.
- [ ] Back up Pink on the Dell first (separate tree; this fork does
  not touch it).
- [ ] Record a prior `VICTORY_PIPELINE_BOOK=1` run first if `victory
  warm` is to be used — warm has nothing to do without recorded
  `known-*.bin` files.
- [ ] Expect a one-time full shader re-translation on the first run
  after the fingerprint fix (item 3): old cache entries are orphaned,
  never served under a mismatched key. This is the fix working, not a
  regression.

### First run — 6 GB profile

- [ ] Run `Play-VIctory-6GB.cmd` (Series S). Do not invoke the exe
  directly — the launcher is what turns Ports 6/7 and upload-ahead on.
- [ ] Pass is a world frame; partial is device loss with a prompt
  `0x47` exit or loading further than the last Pink run. (Same bar as
  the Pink run-134 prompt.)
- [ ] Same save, same warm cache, same ≥1,000-draws interval
  threshold, same stop rule for any A/B (bug-journal discipline).

### Measurement tasks (do these on the first run; no numbers are baked in)

1. **`VICTORY_CARD_ROOM_FOR_TARGETS_MB`** — the default 3,072 MiB
   targets-room reservation (`resource.rs:1929-1946`) is sized for
   larger cards; on a 6 GB card it plus the 384 MiB card-room
   reservation consumes ~3.5 GiB of the ~4.7 GiB (90%) texture line
   before any texture is made. Watch the first world frame for
   texture-queue stalls / early `resource::room()` refusals, and
   decide a lower value from the census — do not guess one now.
2. **Upscaler scratch landing at MB=384** — confirm the ~20.1 MiB
   neural-upscaling scratch buffer lands GPU-local under
   `MIN_KB=4096` / MB=384 (reserve 48 MiB = 384/8), via
   `VICTORY_TRACE_BUFFER_PLACEMENT` (diagnostics build). Note the
   quota-refusal log lines too — the new `CARD_QUOTA_REFUSED` counter
   makes quota refusals visible in a plain release build for the first
   time. Also decide by measurement whether the 4 MiB floor should
   drop toward 64 KiB at 6 GB. Note: MB caps padded bytes and excludes
   "before" twins, so real VRAM cost is up to ~2× MB for written
   copies; and a refused buffer is never re-asked — it stays in
   system memory for the session, so the first world frame is the
   decisive measurement.
3. **Port 6 env assertion** — assert the env is actually set in the
   run: `VICTORY_PORT_GUARD=1`, `VICTORY_PORT_JOURNAL=1`,
   `VICTORY_UPLOAD_AHEAD=1` (all three are off by default in code;
   the launcher sets them). If the run bypasses the launcher, all
   three are silently off and the run measures the wrong thing.
   `VICTORY_GUARD_HOT` stays off (measured worse).
4. **DLSS Dell gate (only after the wiring lands — not yet)** — the
   Streamline log must show no "Please provide correct application
   id" line, and `slIsFeatureSupported(kFeatureDLSS)` must be true
   after device creation. Until the wiring exists, the only DLSS task
   is the fetch + SHA-256 pin (see `IMPLEMENTATION_REPORT.md`, "Next
   step"). If NGX still refuses with the fresh UUID, the fallback is
   to request an NVIDIA-issued application ID — there is no documented
   self-service path for one.

### A/B tasks for later runs

- Async present (`VICTORY_ASYNC_PRESENT=1` vs unset, same save):
  present-call ms/frame and heavy-frame median/p95.
- Slow-queue cap: only observable with `VICTORY_PIPELINE_WORKERS`
  set or on a non-limited-RAM machine — on the Dell the cap is 2
  either way.
- Residency: implement the adaptive mip cap (default-off
  `VICTORY_MIP_CAP`) only after a Dell run shows VRAM-pressure
  texture behaviour worth capping.
