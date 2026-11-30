//! Translated shaders kept on disk (decision 0003): under the configured
//! cache folder, keyed by the container's content and by the translator
//! (the BLAKE3 of its sources) and its settings, so a changed translator
//! never serves an old translation. Entries go through
//! `victory-pipeline`'s content-addressed cache, which writes them
//! atomically; an entry that does not read back is translated again.
//!
//! The entry is our own encoding of [`HostShader`]: a field added to it
//! must be added to `encode` and `decode` too (entries of older builds
//! are ignored anyway).

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use victory_pipeline::{Cache, Converter};
use victory_shader::emit::{HostShader, StaticSampler, UserData};
use victory_shader::resource::RootIndexedView;
use victory_shader::{HwStage, RootType};

static CACHE: OnceLock<Cache> = OnceLock::new();
static HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);

/// Keeps translated shaders in `dir` from now on.
pub fn use_shader_cache(dir: PathBuf) {
    match Cache::open(dir) {
        Ok(cache) => {
            let _ = CACHE.set(cache);
        }
        Err(e) => tracing::warn!(error = %e, "no shader cache"),
    }
}

/// Shaders found in the cache and translated since the start.
pub(crate) fn counts() -> (u64, u64) {
    (HITS.load(Ordering::Relaxed), MISSES.load(Ordering::Relaxed))
}

/// The switches that pick the form of a wave64 program, and the exact
/// rewrites of `victory_shader::emit::cost`: each one's value joins the key
/// as `name=value` (unset: `name=`), so a run with a switch set is never
/// served translations cached without it.
const WAVE_SWITCHES: [&str; 22] = [
    "VICTORY_WAVE_WIDE",
    "VICTORY_WAVE_WIDE_ONLY",
    "VICTORY_PAIR_MEET",
    "VICTORY_PAIR_MEET_SKIP",
    "VICTORY_WAVE_DEEP_SKIPS",
    "VICTORY_WAVE_OWN_BITS",
    "VICTORY_WAVE_LOCAL",
    "VICTORY_LANE_SPLIT",
    "VICTORY_WAVE_STRICT_DIGESTS",
    "VICTORY_WAVE_NOLOCAL_DIGESTS",
    "VICTORY_WAVE_IDIOM_FIRST",
    "VICTORY_F16_NEAREST",
    "VICTORY_HELPER_OWN",
    "VICTORY_FIRSTLANE_OWN",
    "VICTORY_FIRST_HALF",
    "VICTORY_STRICT_JOINS",
    "VICTORY_MESH_OUTPUT_STRICT",
    "VICTORY_BVH_FENCES",
    "VICTORY_BVH_BOUNDS",
    "VICTORY_WATER_TILE_SLOTS",
    // The exact rewrites of `victory_shader::emit::cost`.
    "VICTORY_MINMAX_NONZERO",
    "VICTORY_MED3_CLAMP",
];

/// Switches `VICTORY_SHADER_SWITCHES` lists that are already in the key in
/// another form, or are not run-time switches at all, so the loop over that
/// list in [`build_fixed`] skips them (a name here must still be a switch
/// the translator reads; the test below asserts that):
///
/// - `VICTORY_SHADER_SOURCE_HASH` / `VICTORY_SHADER_SWITCHES`: set at build
///   time by `victory-shader/build.rs`, not read from the environment at
///   run time; the translator's source is already in the key as
///   `VICTORY_TRANSLATOR` (BLAKE3 over a wider input set, `build.rs`).
/// - `VICTORY_DEFRAG` / `VICTORY_LDS_FLAGS`: the on/off bytes in
///   [`build_fixed`].
/// - `VICTORY_PORT_CBV`: the conditional `VICTORY_PORT_CBV=1` there.
/// - `VICTORY_SHADER_LOOP_LIMIT` / `VICTORY_GROUP_SYNC` /
///   `VICTORY_SHADER_OPT`: `loop_limit()` / `group_sync()` /
///   `shader_opt()`, hashed as numbers there.
/// - `VICTORY_RDNA_FLOAT`: the float rewrites' bits via `host_rdna()` in
///   `host_settings()` (only when the host is RDNA hardware; elsewhere the
///   switch is inert, `emit::lower::host_rdna`).
/// - `VICTORY_WARP`: which adapter the host device is made on; the
///   translation sees only the host facts in `host_settings()`.
const COVERED_SWITCHES: [&str; 10] = [
    "VICTORY_SHADER_SOURCE_HASH",
    "VICTORY_SHADER_SWITCHES",
    "VICTORY_DEFRAG",
    "VICTORY_LDS_FLAGS",
    "VICTORY_PORT_CBV",
    "VICTORY_SHADER_LOOP_LIMIT",
    "VICTORY_GROUP_SYNC",
    "VICTORY_SHADER_OPT",
    "VICTORY_RDNA_FLOAT",
    "VICTORY_WARP",
];

/// What identifies a translation beside its container: the translator
/// (the BLAKE3 of its sources, `build.rs`), the settings it runs with, and
/// what it was told of the host. Not our executable: a rebuild of anything
/// else used to translate every shader again.
fn build() -> [u8; 32] {
    static FIXED: OnceLock<Vec<u8>> = OnceLock::new();
    let fixed = FIXED.get_or_init(build_fixed);
    let mut hash = blake3::Hasher::new();
    hash.update(fixed);
    for value in victory_shader::emit::host_settings() {
        hash.update(&value.to_le_bytes());
    }
    *hash.finalize().as_bytes()
}

/// The key's fixed part, before the host facts join it in [`build`].
/// Built once per process (there); also read directly by the test below,
/// which asserts every switch the translator reads is in it.
fn build_fixed() -> Vec<u8> {
    let limit = victory_shader::emit::loop_limit();
    if limit != victory_shader::emit::DEFAULT_LOOP_LIMIT {
        tracing::warn!(
            limit,
            "VICTORY_SHADER_LOOP_LIMIT: translated loops stop sooner"
        );
    }
    let mut bytes = env!("VICTORY_TRANSLATOR").as_bytes().to_vec();
    bytes.extend_from_slice(&limit.to_le_bytes());
    // Which group barriers wait is part of the translation too.
    bytes.push(victory_shader::emit::group_sync());
    // So are the switches that pick the form of a wave64 program:
    // without them here a run with `VICTORY_WAVE_WIDE=0` was
    // served the translations an earlier run of the same
    // executable had cached with the switch unset.
    for name in WAVE_SWITCHES {
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(b'=');
        if let Some(value) = std::env::var_os(name) {
            bytes.extend_from_slice(value.as_encoded_bytes());
        }
        bytes.push(0);
    }
    // The defrag translation and LDS flag-region lowering are both
    // enabled unless their switch is exactly "0".
    for name in ["VICTORY_DEFRAG", "VICTORY_LDS_FLAGS"] {
        bytes.push(u8::from(std::env::var_os(name).is_none_or(|v| v != "0")));
    }
    // And which clean-up passes ran over the translated code.
    bytes.extend_from_slice(&victory_shader::emit::shader_opt().to_le_bytes());
    // Renderer port 5 (`VICTORY_PORT_CBV=1`): constant buffers read as raw
    // bytes. Only when on, so the translations cached without it keep
    // their key.
    if victory_shader::emit::constants_raw() {
        bytes.extend_from_slice(b"VICTORY_PORT_CBV=1");
    }
    // And every other switch the translator reads, as `victory-shader`
    // lists them (`VICTORY_SHADER_SWITCHES`, emitted by `build.rs` from
    // the same scan as `victory-shader/build.rs`): a new switch joins the
    // key without another edit here, so the hand list above cannot drift
    // from what the translator reads. Names already in the key in another
    // form are skipped (see `COVERED_SWITCHES`).
    for name in env!("VICTORY_SHADER_SWITCHES").split(',').filter(|n| !n.is_empty()) {
        if WAVE_SWITCHES.contains(&name) || COVERED_SWITCHES.contains(&name) {
            continue;
        }
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(b'=');
        if let Some(value) = std::env::var_os(name) {
            bytes.extend_from_slice(value.as_encoded_bytes());
        }
        bytes.push(0);
    }
    bytes
}

/// The fingerprint for this host and the current translator.
pub(crate) fn translation() -> [u8; 32] {
    // The view heap's null slot differs by host GPU. Probe it before
    // reading the host settings, so a cached shader has the right clamp.
    crate::descriptor::host::probe_view_limit();
    build()
}

/// Puts the translation of `container` into the cache before any title asks
/// for it (`victory shaders`): whether it was there already, or why it does
/// not translate. The host is opened first, as a run does: what the card
/// can do decides the form of some programs.
pub fn precompile(container: &[u8]) -> Result<bool, String> {
    let _ = crate::host::host();
    let misses = MISSES.load(Ordering::Relaxed);
    host_shader(container)?;
    // (Counts other threads' misses too: the caller only adds them up.)
    Ok(MISSES.load(Ordering::Relaxed) == misses)
}

/// The translation of a console shader container, from the cache when
/// there is one.
pub(crate) fn host_shader(container: &[u8]) -> Result<HostShader, String> {
    let translate = |c: &[u8]| {
        let hash = blake3::hash(c).to_hex();
        victory_shader::emit::with_shader(&hash[..16], || victory_shader::emit::translate(c))
            .map_err(|e| e.to_string())
    };
    match CACHE.get() {
        Some(cache) => cached(cache, &translation(), container, translate),
        None => translate(container),
    }
}

/// The cache entry's converter: the build and the container in, the
/// encoded translation out. `ran` tells a miss from a hit.
struct Translate<F> {
    translate: F,
    ran: AtomicBool,
}

impl<F: Fn(&[u8]) -> Result<HostShader, String> + Send + Sync> Converter for Translate<F> {
    fn id(&self) -> &'static str {
        "shader.dxil"
    }
    fn version(&self) -> u32 {
        // The build fingerprint in the input does the versioning.
        1
    }
    fn convert(&self, input: &[u8]) -> anyhow::Result<Vec<u8>> {
        self.ran.store(true, Ordering::Relaxed);
        let shader = (self.translate)(&input[32..]).map_err(anyhow::Error::msg)?;
        Ok(encode(&shader))
    }
}

fn cached(
    cache: &Cache,
    build: &[u8; 32],
    container: &[u8],
    translate: impl Fn(&[u8]) -> Result<HostShader, String> + Send + Sync,
) -> Result<HostShader, String> {
    let input = [&build[..], container].concat();
    let converter = Translate {
        translate,
        ran: AtomicBool::new(false),
    };
    for _ in 0..2 {
        let path = cache
            .get_or_convert(&converter, &input)
            .map_err(|e| format!("{e:#}"))?;
        if let Some(shader) = std::fs::read(&path).ok().and_then(|b| decode(&b)) {
            let (counter, what) = if converter.ran.load(Ordering::Relaxed) {
                (&MISSES, "translated and cached")
            } else {
                (&HITS, "from the cache")
            };
            counter.fetch_add(1, Ordering::Relaxed);
            tracing::debug!(path = %path.display(), "shader {what}");
            return Ok(shader);
        }
        tracing::debug!(path = %path.display(), "unreadable shader cache entry; translating again");
        let _ = std::fs::remove_file(&path);
    }
    MISSES.fetch_add(1, Ordering::Relaxed);
    (converter.translate)(container)
}

const MAGIC: &[u8; 4] = b"VSH1";
const STAGES: [HwStage; 8] = [
    HwStage::Ls,
    HwStage::Hs,
    HwStage::Es,
    HwStage::Gs,
    HwStage::Vs,
    HwStage::Ps,
    HwStage::Ms,
    HwStage::Cs,
];

fn root_code(r: RootType) -> u32 {
    match r {
        RootType::Constants => 0,
        RootType::Descriptor => 1,
        RootType::Table => 2,
        RootType::ImmediateSampler => 3,
        RootType::ResourceHeap => 4,
        RootType::SamplerHeap => 5,
        RootType::Other(x) => 6 + x,
    }
}

fn root_type(code: u32) -> RootType {
    match code {
        0 => RootType::Constants,
        1 => RootType::Descriptor,
        2 => RootType::Table,
        3 => RootType::ImmediateSampler,
        4 => RootType::ResourceHeap,
        5 => RootType::SamplerHeap,
        x => RootType::Other(x - 6),
    }
}

/// Little-endian words and length-prefixed lists.
fn encode(s: &HostShader) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    let word = |out: &mut Vec<u8>, v: u32| out.extend(v.to_le_bytes());
    let stage = STAGES.iter().position(|&x| x == s.stage).unwrap_or(0) as u32;
    word(&mut out, stage);
    word(&mut out, s.dxil.len() as u32);
    out.extend(&s.dxil);
    word(&mut out, s.user_data.len() as u32);
    for u in &s.user_data {
        for v in [u.index, u32::from(u.slot), root_code(u.root), u.dword] {
            word(&mut out, v);
        }
    }
    word(&mut out, s.samplers.len() as u32);
    for sampler in &s.samplers {
        for &v in sampler {
            word(&mut out, v);
        }
    }
    word(&mut out, s.static_samplers.len() as u32);
    for t in &s.static_samplers {
        let [u, v, w] = t.address;
        let words = [
            t.filter,
            u,
            v,
            w,
            t.mip_lod_bias.to_bits(),
            t.max_anisotropy,
            t.comparison,
            t.border,
            t.min_lod.to_bits(),
            t.max_lod.to_bits(),
        ];
        for v in words {
            word(&mut out, v);
        }
    }
    for slots in [&s.root_cbvs, &s.root_srvs, &s.root_uavs] {
        word(&mut out, slots.len() as u32);
        out.extend(slots);
    }
    word(&mut out, s.root_indexed_views.len() as u32);
    for view in &s.root_indexed_views {
        for value in [
            u32::from(view.table_slot),
            u32::from(view.constant_slot),
            view.constant_dword,
            view.byte_offset,
            u32::from(view.shift),
        ] {
            word(&mut out, value);
        }
    }
    out
}

fn decode(bytes: &[u8]) -> Option<HostShader> {
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            let (head, rest) = self.0.split_at_checked(n)?;
            self.0 = rest;
            Some(head)
        }
        fn word(&mut self) -> Option<u32> {
            Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
        }
        fn list(&mut self) -> Option<Vec<u8>> {
            let n = self.word()? as usize;
            Some(self.take(n)?.to_vec())
        }
    }
    let mut r = Reader(bytes);
    if r.take(4)? != MAGIC {
        return None;
    }
    let stage = *STAGES.get(r.word()? as usize)?;
    let dxil = r.list()?;
    let n = r.word()? as usize;
    let mut user_data = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        user_data.push(UserData {
            index: r.word()?,
            slot: u8::try_from(r.word()?).ok()?,
            root: root_type(r.word()?),
            dword: r.word()?,
        });
    }
    let n = r.word()? as usize;
    let mut samplers = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        samplers.push([r.word()?, r.word()?, r.word()?, r.word()?]);
    }
    let n = r.word()? as usize;
    let mut static_samplers = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        static_samplers.push(StaticSampler {
            filter: r.word()?,
            address: [r.word()?, r.word()?, r.word()?],
            mip_lod_bias: f32::from_bits(r.word()?),
            max_anisotropy: r.word()?,
            comparison: r.word()?,
            border: r.word()?,
            min_lod: f32::from_bits(r.word()?),
            max_lod: f32::from_bits(r.word()?),
        });
    }
    let root_cbvs = r.list()?;
    let root_srvs = r.list()?;
    let root_uavs = r.list()?;
    let n = r.word()? as usize;
    let mut root_indexed_views = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        root_indexed_views.push(RootIndexedView {
            table_slot: u8::try_from(r.word()?).ok()?,
            constant_slot: u8::try_from(r.word()?).ok()?,
            constant_dword: r.word()?,
            byte_offset: r.word()?,
            shift: u8::try_from(r.word()?).ok().filter(|&s| s < 32)?,
        });
    }
    r.0.is_empty().then_some(HostShader {
        stage,
        dxil,
        user_data,
        samplers,
        static_samplers,
        root_cbvs,
        root_srvs,
        root_uavs,
        root_indexed_views,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shader() -> HostShader {
        HostShader {
            stage: HwStage::Ps,
            dxil: b"DXBC and the rest".to_vec(),
            user_data: vec![UserData {
                index: 8,
                slot: 1,
                root: RootType::Table,
                dword: 0,
            }],
            samplers: vec![[0x400, 0xc0_0000, 0x18f0_0000, 0]],
            static_samplers: vec![StaticSampler::from_words([
                0x400,
                0xc0_0000,
                0x18f0_0000,
                0,
            ])],
            root_cbvs: vec![2],
            root_srvs: vec![0, 3],
            root_uavs: vec![1],
            root_indexed_views: vec![RootIndexedView {
                table_slot: 1,
                constant_slot: 2,
                constant_dword: 3,
                byte_offset: 32,
                shift: 5,
            }],
        }
    }

    #[test]
    fn defrag_and_lds_modes_have_distinct_keys() {
        const RESULT: &str = "VICTORY_TEST_SHADER_FINGERPRINT_FILE";
        if let Some(path) = std::env::var_os(RESULT) {
            // Every child starts with the same unprobed host settings.
            std::fs::write(path, build()).unwrap();
            return;
        }

        // Settings are cached for the lifetime of the process.
        let key = |defrag: Option<&str>, lds: Option<&str>| -> [u8; 32] {
            let path = tempfile::NamedTempFile::new().unwrap().into_temp_path();
            let mut child = std::process::Command::new(std::env::current_exe().unwrap());
            child.args([
                "--exact",
                "shader_cache::tests::defrag_and_lds_modes_have_distinct_keys",
            ]);
            child.env(RESULT, path.as_os_str());
            for (name, value) in [("VICTORY_DEFRAG", defrag), ("VICTORY_LDS_FLAGS", lds)] {
                match value {
                    Some(v) => child.env(name, v),
                    None => child.env_remove(name),
                };
            }
            assert!(child.status().unwrap().success());
            std::fs::read(path).unwrap().try_into().unwrap()
        };

        let on = key(None, None);
        let modes = [
            on,
            key(Some("0"), None),
            key(None, Some("0")),
            key(Some("0"), Some("0")),
        ];
        assert_eq!(std::collections::HashSet::from(modes).len(), 4);
        assert_eq!(key(Some("1"), Some("1")), on);
        assert_eq!(key(Some(""), Some("00")), on);
    }

    /// Every switch the translator reads joins the live key: each name in
    /// `VICTORY_SHADER_SWITCHES` is either in the key as `name=value` or is
    /// listed in `COVERED_SWITCHES` with where its value already joins it.
    /// (The `cost.rs` test is the template; it only covers the auto list,
    /// not this key.) A new switch fails here until it is classified,
    /// instead of silently missing the key as the next switch would have
    /// before this fix.
    #[test]
    fn every_shader_switch_is_in_the_live_key() {
        let fixed_bytes = build_fixed();
        let fixed = String::from_utf8_lossy(&fixed_bytes);
        for name in env!("VICTORY_SHADER_SWITCHES").split(',').filter(|n| !n.is_empty()) {
            let needle = format!("{name}=");
            assert!(
                fixed.contains(needle.as_str()) || COVERED_SWITCHES.contains(&name),
                "{name}: in neither the live key nor COVERED_SWITCHES"
            );
        }
        // And the covered list names nothing the translator does not read.
        for name in COVERED_SWITCHES {
            assert!(
                env!("VICTORY_SHADER_SWITCHES").split(',').any(|n| n == name),
                "{name}: covered but not a translator switch"
            );
        }
    }

    #[test]
    fn translations_come_back_from_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::open(dir.path()).unwrap();
        let build = [7u8; 32];
        let container = b"a console container".as_slice();
        let runs = AtomicU64::new(0);
        let translate = |_: &[u8]| {
            runs.fetch_add(1, Ordering::Relaxed);
            Ok(shader())
        };
        assert_eq!(cached(&cache, &build, container, translate), Ok(shader()));
        assert_eq!(cached(&cache, &build, container, translate), Ok(shader()));
        assert_eq!(runs.load(Ordering::Relaxed), 1, "the second came from disk");

        // Another build translates again.
        assert_eq!(cached(&cache, &[8; 32], container, translate), Ok(shader()));
        assert_eq!(runs.load(Ordering::Relaxed), 2);

        // A damaged entry is a miss, translated and stored again.
        for e in walk(dir.path()) {
            std::fs::write(e, b"VSH1 broken").unwrap();
        }
        assert_eq!(cached(&cache, &build, container, translate), Ok(shader()));
        assert_eq!(runs.load(Ordering::Relaxed), 3);
        assert_eq!(cached(&cache, &build, container, translate), Ok(shader()));
        assert_eq!(runs.load(Ordering::Relaxed), 3);

        // Failures are not stored.
        let fail = |_: &[u8]| Err::<HostShader, _>("unsupported".to_owned());
        assert!(cached(&cache, &build, b"other", fail).is_err());
    }

    fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.path().is_dir() {
                files.extend(walk(&e.path()));
            } else {
                files.push(e.path());
            }
        }
        files
    }

    #[test]
    fn entries_round_trip_and_reject_damage() {
        let bytes = encode(&shader());
        assert_eq!(decode(&bytes), Some(shader()));
        assert_eq!(decode(&bytes[..bytes.len() - 1]), None);
        assert_eq!(decode(&[bytes.as_slice(), &[0]].concat()), None);
        assert_eq!(decode(b"VSH0"), None);
    }
}
