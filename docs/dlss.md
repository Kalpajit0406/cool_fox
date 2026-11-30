# DLSS Super Resolution (Streamline 2.14.16) — identity, fetch, Dell gate

Status: **identity + fetcher landed; no wiring yet.** The module
(`crates/victory-gpu/src/dlss.rs`) holds the NGX identity constants and
the rules the wiring must follow. There is no `slInit` call site in the
tree, no Streamline headers are vendored, and no DLL is loaded. Setting
`VICTORY_DLSS=1` today changes nothing.

## Identity

NGX identity is either/or (Streamline Programming Guide 2.14.16,
§2.2.2): `applicationId`, or (`projectId` + `engine` + `engineVersion`).
This fork uses the second form, following the VIctory-NVIDIA pattern
(validated 15/15 DLSS SR passes on Streamline 2.14.16 / NGX 310.9.16):

| Field | Value | Source |
|---|---|---|
| `application_id` | `0` | Guide §2.2.2 (optional when engine is given) |
| `engine` | `eCustom` (0) | Guide §2.2.2 (first enumerator) |
| `engine_version` | `"cool_fox 0.1"` | Fork's own version string |
| `project_id` | `2a7196c2-cbe6-43ee-87ae-6bd500f9f898` | Fresh UUID v4 minted for this fork only, 2026-11-30 |

Never copy VIctory-NVIDIA's UUID (`6f0d7b2e-…`) — that would impersonate
its project identity. The fork's UUID is recorded in `dlss.rs` and in
`~/workspace/cool_fox_impl/impl-group3-changelog.md`.

## OTA off

Clear **both** `eAllowOTA` (1<<3) **and** `eLoadDownloadedPlugins`
(1<<6). Both are on by default (default flags:
`eDisableCLStateTracking | eAllowOTA | eLoadDownloadedPlugins`), and
clearing only one is not OTA-off. `eAllowOTA` off is the load-bearing bit.
Unsettled nuance (DeepWiki only): whether mandatory OTA updates are
affected by `eLoadDownloadedPlugins` — settle against the fetched
headers before claiming "no OTA of any kind".

## Fetch

```
powershell -ExecutionPolicy Bypass -File scripts\get-streamline-sdk.ps1
```

- Fetches the Streamline **2.14.16** release zip from GitHub Releases
  (tag `v2.14.16`), resolving the asset through the Releases API — never
  the auto-generated "Source code" archive (no binaries in it).
- **SHA-256 pin: TBD at first fetch.** No hash is published on NVIDIA's
  docs pages, so none is baked in. The script **refuses to proceed**
  while `$ExpectedSha256` is empty or a placeholder. Fill it after
  verifying the zip yourself (`Get-FileHash -Algorithm SHA256`) and
  record it here as well. Do not invent a hash.
- Verifies every DLL's Authenticode signature
  (`Get-AuthenticodeSignature`, must be `Valid`) before copying anything.
- Installs to `%LOCALAPPDATA%\cool_fox\streamline-sdk\2.14.16`
  (`bin\x64\` + `include\`), outside the repo — no `.gitignore` change
  needed. DLLs fetched: `sl.interposer.dll`, `sl.common.dll`,
  `sl.dlss.dll`, `nvngx_dlss.dll`. Headers: `sl.h`, `sl_consts.h`,
  `sl_dlss.h`. No frame-generation DLLs (DLSS FG is RTX 40+ only).
- Writes a receipt (`streamline-sdk.receipt.txt`) with the version, asset
  name, SHA-256, and signature results.
- Never vendors DLLs in the repo. The runtime must still check
  `WinVerifyTrust` plus `sl::security::verifyEmbeddedSignature` (full
  paths) before loading — the fetcher is the fetch-time half, not a
  substitute (Guide §2.1.1).

## Wiring rules (for the step that adds `slInit`)

- Call `slInit` **before any DX/VK call**, and **never in `DLLMain`**
  (deadlock risk) — Guide §2.2.1.
- Manual hooking: hand the host device over; the direct queue and swap
  chain go through Streamline's proxies (Guide §2.2.2, §2.1).
- Use the canonical `kBufferTypeMotionVectors = 1`. NVIDIA's own 2.14.x
  guides also use `sl::kBufferTypeMvec` — most plausibly an alias in
  `sl_consts.h`; confirm from the fetched headers, use the canonical name
  either way.
- Motion-vector scale: normalized [-1, 1] space → `{1.0, 1.0}`; pixel
  space → `{1 / renderWidth, 1 / renderHeight}` (DLSS-G guide §7.0).
- `slSetTag` is deprecated in favour of `slSetTagForFrame`; the
  `eUseFrameBasedResourceTagging` preference flag must be set to enforce
  it. Its bit value was not captured — read it from `sl_consts.h` after
  fetching; do not guess.
- DLSS SR only. No frame generation (RTX 40+; the Dell's RTX 3050 cannot
  use it), no MFG Unlocker bundling.

## Dell gate

A run claims DLSS works only when **both** hold:

1. No "Please provide correct application id" line in the Streamline log.
2. `slIsFeatureSupported(kFeatureDLSS)` is true after device creation.

If NGX still refuses, the fallback is to request an NVIDIA-issued
application ID — there is no documented self-service path for one.
Reported (not verified verbatim) cost of having no application ID:
NVIDIA's DLSS SR checklist is reported to say future hardware support,
bug fixes, and over-the-air updates for DLSS Super Resolution may not
work in the absence of a game-specific application ID.

## Sources

- Streamline Programming Guide 2.14.16:
  <https://github.com/NVIDIA-RTX/Streamline/blob/main/docs/ProgrammingGuide.md>
- Streamline releases:
  <https://github.com/NVIDIA-RTX/Streamline/releases>
- DLSS-G guide 2.14.1 (mvec scale, `kBufferTypeMvec` usage):
  <https://github.com/NVIDIA-RTX/Streamline/blob/main/docs/ProgrammingGuideDLSS_G.md>
- NVIDIA forum, either/or identity rule + app_id=0 failure log:
  <https://forums.developer.nvidia.com/t/need-ngx-dlss-applicationid-for-custom-vulkan-streamline-integration/369143>
- Validation: `~/workspace/cool_fox_impl/validation/D-sdk-docs.md` §1;
  `~/workspace/gta6/VICTORY_NVIDIA_TAKEAWAYS.md` §0, §33.
