//! DLSS Super Resolution via NVIDIA Streamline 2.14.16: NGX identity and
//! the rules the wiring must follow (Group 3, item 7).
//!
//! This module is identity and policy only. It makes no Streamline call and
//! loads no DLL: there is no `slInit` call site in the tree yet (cool_fox
//! has zero DLSS/Streamline code at this base) and no Streamline headers
//! are vendored. The headers and DLLs arrive through
//! `scripts/get-streamline-sdk.ps1`, and the `slInit` wiring is a later,
//! build-gated step. Until then every function here is inert: nothing in
//! the tree calls [`enabled`], and DLSS stays off unless the user sets
//! `VICTORY_DLSS=1` *and* the wiring lands.
//!
//! Identity (Streamline Programming Guide 2.14.16, §2.2.2 —
//! <https://github.com/NVIDIA-RTX/Streamline/blob/main/docs/ProgrammingGuide.md>):
//! NGX identity is either/or — `applicationId`, or (`projectId` + `engine`
//! + `engineVersion`). This fork uses the second form, following the
//! VIctory-NVIDIA pattern (`~/workspace/gta6/VICTORY_NVIDIA_TAKEAWAYS.md`
//! §0, validated 15/15 DLSS SR passes on Streamline 2.14.16 / NGX
//! 310.9.16): `application_id` 0, engine `eCustom`, an engine version, and
//! a self-generated UUID v4 as `projectId`. The UUID below was minted for
//! this fork only (2026-11-30, `python3 -c "import uuid; print(uuid.uuid4())"`);
//! never copy VIctory-NVIDIA's UUID — that would impersonate its project
//! identity.
//!
//! OTA is off by clearing **both** `eAllowOTA` (1<<3) **and**
//! `eLoadDownloadedPlugins` (1<<6): both are on by default (the default
//! flags are `eDisableCLStateTracking | eAllowOTA | eLoadDownloadedPlugins`),
//! and clearing only one is not OTA-off. `eAllowOTA` off is the
//! load-bearing bit (it stops the updater from looking). One nuance is
//! unsettled (DeepWiki only, not the guide): whether mandatory OTA updates
//! are affected by `eLoadDownloadedPlugins`; settle it against the fetched
//! headers before claiming "no OTA of any kind".
//!
//! Scope: DLSS Super Resolution only, on the RTX 3050 (RTX 20+). DLSS
//! Frame Generation is RTX 40+ and stays OUT — there is no FG backend in
//! this tree and none is added here.
//!
//! Integration rules the wiring must follow (Programming Guide §2.2.1,
//! §2.1.1): call `slInit` before any DX/VK call, and never in `DLLMain`
//! (deadlock risk). Validate the digital signature on every `sl.*.dll`
//! and `nvngx_dlss.dll` with `WinVerifyTrust` plus
//! `sl::security::verifyEmbeddedSignature`, passing full paths, before
//! loading; refuse to load on failure. Use manual hooking (the host device
//! is handed over; the direct queue and swap chain go through Streamline's
//! proxies) — the right shape for a translation layer that owns its own
//! device and swap chain.
//!
//! Dell gate (no run can claim DLSS works until both hold): no "Please
//! provide correct application id" line in the Streamline log, and
//! `slIsFeatureSupported(kFeatureDLSS)` true after device creation. If
//! NGX still refuses, the fallback is to request an NVIDIA-issued
//! application ID — there is no documented self-service path for one.
//! Cost of having no application ID, as reported (not a verified verbatim
//! quote): NVIDIA's DLSS SR checklist is reported to say future hardware
//! support, bug fixes, and over-the-air updates for DLSS Super Resolution
//! may not work in the absence of a game-specific application ID.

// Dormant until the `slInit` wiring lands (see above): nothing calls this
// module yet, so its public surface would trip `dead_code` under CI's
// `-D warnings`. Remove this once the wiring calls it.
#![allow(dead_code)]

/// The NGX application ID: 0 — this fork has no NVIDIA-issued ID, and
/// needs none under the either/or rule (see the module docs).
pub const APPLICATION_ID: u32 = 0;

/// `EngineType::eCustom` (value 0, the first enumerator — Programming
/// Guide §2.2.2). A custom engine, so the driver verifies that the project
/// ID is GUID-like.
pub const ENGINE_CUSTOM: u32 = 0;

/// The engine version reported to NGX alongside the project ID.
/// VIctory-NVIDIA used `"VIctory 0.1"`; this fork reports its own name.
pub const ENGINE_VERSION: &str = "cool_fox 0.1";

/// The project ID NGX is given: a fresh UUID v4 minted for this fork only
/// (2026-11-30). Never replace this with another project's UUID.
pub const PROJECT_ID: &str = "2a7196c2-cbe6-43ee-87ae-6bd500f9f898";

/// `PreferenceFlags::eDisableCLStateTracking` (1<<0): the host restores
/// command-list state after `slEvaluate`. On by default.
pub const FLAG_DISABLE_CL_STATE_TRACKING: u32 = 1 << 0;

/// `PreferenceFlags::eUseManualHooking` (1<<2): advanced manual-hooking
/// mode — the wiring this fork wants (see the module docs).
pub const FLAG_USE_MANUAL_HOOKING: u32 = 1 << 2;

/// `PreferenceFlags::eAllowOTA` (1<<3): enables downloading of OTA updates
/// for Streamline and NGX; invokes the OTA updater. On by default.
pub const FLAG_ALLOW_OTA: u32 = 1 << 3;

/// `PreferenceFlags::eUseDXGIFactoryProxy` (1<<5): DXGI factory proxy
/// instead of v-table patching; for overlay compatibility with manual
/// hooking.
pub const FLAG_USE_DXGI_FACTORY_PROXY: u32 = 1 << 5;

/// `PreferenceFlags::eLoadDownloadedPlugins` (1<<6): enables loading of
/// plugins downloaded OTA, to be used with `eAllowOTA`. On by default.
pub const FLAG_LOAD_DOWNLOADED_PLUGINS: u32 = 1 << 6;

/// The default preference flags (Programming Guide §2.2.2):
/// `eDisableCLStateTracking | eAllowOTA | eLoadDownloadedPlugins`.
/// OTA is ON unless explicitly cleared.
pub const DEFAULT_FLAGS: u32 =
    FLAG_DISABLE_CL_STATE_TRACKING | FLAG_ALLOW_OTA | FLAG_LOAD_DOWNLOADED_PLUGINS;

/// Clear both OTA bits from `flags`. Clearing only one is not OTA-off.
pub const fn ota_off_flags(flags: u32) -> u32 {
    flags & !FLAG_ALLOW_OTA & !FLAG_LOAD_DOWNLOADED_PLUGINS
}

/// The preference flags `slInit` must receive once the wiring lands: the
/// defaults with OTA off, plus manual hooking and the DXGI factory proxy.
/// (`eAllowOTA` off is the load-bearing bit; see the module docs for the
/// mandatory-update nuance.)
pub const fn preferences_flags() -> u32 {
    ota_off_flags(DEFAULT_FLAGS) | FLAG_USE_MANUAL_HOOKING | FLAG_USE_DXGI_FACTORY_PROXY
}

/// What `slInit` must be given, as plain data (no FFI: the headers are not
/// in the tree yet). The wiring fills a Streamline `Preferences` from this.
#[derive(Clone, Copy, Debug)]
pub struct Preferences {
    /// [`APPLICATION_ID`]: 0.
    pub application_id: u32,
    /// [`ENGINE_CUSTOM`]: 0.
    pub engine: u32,
    /// [`ENGINE_VERSION`]: `"cool_fox 0.1"`.
    pub engine_version: &'static str,
    /// [`PROJECT_ID`]: the fork's own UUID v4.
    pub project_id: &'static str,
    /// [`preferences_flags`]: OTA off, manual hooking, DXGI factory proxy.
    pub flags: u32,
}

impl Preferences {
    /// The identity and flags for this fork.
    pub const fn new() -> Self {
        Self {
            application_id: APPLICATION_ID,
            engine: ENGINE_CUSTOM,
            engine_version: ENGINE_VERSION,
            project_id: PROJECT_ID,
            flags: preferences_flags(),
        }
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether DLSS is asked for (`VICTORY_DLSS=1`, opt-in; off by default).
/// Read once. Nothing in the tree calls this yet — the `slInit` wiring
/// does not exist — so setting it today changes no behaviour.
pub(crate) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("VICTORY_DLSS").is_some_and(|v| v == "1");
        if on {
            tracing::info!(
                project_id = PROJECT_ID,
                "DLSS Super Resolution asked for (VICTORY_DLSS=1); no Streamline wiring exists yet, so this changes nothing until slInit lands"
            );
        }
        on
    })
}

// ---------------------------------------------------------------------------
// Buffer types (Programming Guide §2.9). The canonical constant for motion
// vectors is `kBufferTypeMotionVectors = 1`. NVIDIA's own 2.14.x guides
// also use `sl::kBufferTypeMvec`; it is most plausibly a short alias in
// `sl_consts.h` / `sl.h`, which was not verified in this pass — confirm it
// from the fetched headers, and use the canonical name in new code either
// way. Do not assert the alias does not exist.

/// `kBufferTypeDepth = 0`.
pub const BUFFER_TYPE_DEPTH: u32 = 0;

/// `kBufferTypeMotionVectors = 1`: object and optional camera motion
/// vectors. The buffer DLSS SR needs alongside colour and depth.
pub const BUFFER_TYPE_MOTION_VECTORS: u32 = 1;

/// `kBufferTypeHUDLessColor = 2`.
pub const BUFFER_TYPE_HUD_LESS_COLOR: u32 = 2;

/// `kBufferTypeScalingInputColor = 3`.
pub const BUFFER_TYPE_SCALING_INPUT_COLOR: u32 = 3;

/// `kBufferTypeScalingOutputColor = 4`.
pub const BUFFER_TYPE_SCALING_OUTPUT_COLOR: u32 = 4;

/// `kBufferTypeNormals = 5`.
pub const BUFFER_TYPE_NORMALS: u32 = 5;

/// The motion-vector scale for `slSetConstants` (DLSS-G guide §7.0):
/// normalized [-1, 1] space takes `{1.0, 1.0}`; pixel space takes
/// `{1 / render_width, 1 / render_height}`.
pub fn motion_vector_scale(pixel_space: bool, render_width: f32, render_height: f32) -> (f32, f32) {
    if pixel_space {
        (1.0 / render_width, 1.0 / render_height)
    } else {
        (1.0, 1.0)
    }
}

/// The Dell gate: both conditions must hold on a run before DLSS is
/// claimed to work (see the module docs). The `kFeatureDLSS` feature tag
/// is named, not valued — its numeric value comes from the fetched
/// headers; do not guess it.
pub const DELL_GATE: [&str; 2] = [
    "no \"Please provide correct application id\" line in the Streamline log",
    "slIsFeatureSupported(kFeatureDLSS) is true after device creation",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ota_off_clears_both_bits_and_keeps_the_rest() {
        assert_eq!(DEFAULT_FLAGS, (1 << 0) | (1 << 3) | (1 << 6));
        let flags = ota_off_flags(DEFAULT_FLAGS);
        assert_eq!(flags, 1 << 0);
        assert_eq!(flags & FLAG_ALLOW_OTA, 0);
        assert_eq!(flags & FLAG_LOAD_DOWNLOADED_PLUGINS, 0);
        // Clearing one bit alone is not OTA-off: the other stays set.
        assert_ne!(DEFAULT_FLAGS & !FLAG_ALLOW_OTA & FLAG_LOAD_DOWNLOADED_PLUGINS, 0);
        assert_ne!(DEFAULT_FLAGS & !FLAG_LOAD_DOWNLOADED_PLUGINS & FLAG_ALLOW_OTA, 0);
    }

    #[test]
    fn preferences_carry_the_identity() {
        let prefs = Preferences::new();
        assert_eq!(prefs.application_id, 0);
        assert_eq!(prefs.engine, 0);
        assert_eq!(prefs.engine_version, "cool_fox 0.1");
        assert_eq!(prefs.project_id, PROJECT_ID);
        assert_eq!(prefs.flags & FLAG_ALLOW_OTA, 0);
        assert_eq!(prefs.flags & FLAG_LOAD_DOWNLOADED_PLUGINS, 0);
        assert_ne!(prefs.flags & FLAG_USE_MANUAL_HOOKING, 0);
        assert_ne!(prefs.flags & FLAG_USE_DXGI_FACTORY_PROXY, 0);
    }

    #[test]
    fn project_id_is_a_fresh_uuid_v4_shape() {
        // 8-4-4-4-12, version nibble '4'. This is a shape check only; the
        // value itself was minted with `uuid.uuid4()` for this fork.
        let id = PROJECT_ID.as_bytes();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[8], b"-");
        assert_eq!(&id[13], b"-");
        assert_eq!(&id[18], b"-");
        assert_eq!(&id[23], b"-");
        assert_eq!(&id[14], b"4");
        // Variant nibble at index 19: 8/9/a/b for a v4 UUID.
        assert!(matches!(id[19], b"8" | b"9" | b"a" | b"b"));
        // Not VIctory-NVIDIA's UUID (impersonating its project identity).
        assert_ne!(PROJECT_ID, "6f0d7b2e-3a41-4c1e-9b57-2d8e4f1a9c30");
    }

    #[test]
    fn motion_vectors_are_buffer_type_one() {
        assert_eq!(BUFFER_TYPE_DEPTH, 0);
        assert_eq!(BUFFER_TYPE_MOTION_VECTORS, 1);
        assert_eq!(BUFFER_TYPE_HUD_LESS_COLOR, 2);
        assert_eq!(BUFFER_TYPE_SCALING_INPUT_COLOR, 3);
        assert_eq!(BUFFER_TYPE_SCALING_OUTPUT_COLOR, 4);
        assert_eq!(BUFFER_TYPE_NORMALS, 5);
    }

    #[test]
    fn motion_vector_scale_follows_the_guide() {
        assert_eq!(motion_vector_scale(false, 1280.0, 720.0), (1.0, 1.0));
        assert_eq!(motion_vector_scale(true, 1280.0, 720.0), (1.0 / 1280.0, 1.0 / 720.0));
    }
}
