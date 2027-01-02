// SPDX-License-Identifier: GPL-3.0-or-later

//! The upsampled view (DSD128, DSD256 and DSD512 DSF files made from a track's DSD64): the part that
//! needs the engine, `dsd-upsample` (see docs/design.md for the scope of this version).
//!
//! The source of a render is the plain DSD64 DSF that sacdfs serves for the track: the
//! engine reads it through its own DSF reader, exactly as it reads a file on disk, so the
//! input bytes are the ones the reference procedure uses by construction. The sink is the
//! engine's own `DsfWriter`, fed the tag the plain file carries, as the engine's file
//! conversion does. The engine's options are the defaults of its command line at each rate
//! (`engine::options`): no gain, no order, no threads setting of our own (the level is the engine's
//! default, -6 dB, by design).
//!
//! [`Plan`] knows the exact size and the header and tag bytes of the output before anything is
//! rendered, so a listing never renders; a test compares it with what the engine writes.

use std::sync::Arc;

pub mod cache;
pub mod cachefs;
#[cfg(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos",
    all(windows, target_arch = "x86_64", feature = "win-cachefs")
))]
mod engine;
#[cfg(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos",
    all(windows, target_arch = "x86_64", feature = "win-cachefs")
))]
pub use engine::{EngineRenderer, options, render};

use crate::tag_bytes::TagBytes;
use crate::track::TrackFile;

/// DSF sizes: the header, and a block (bytes per channel).
pub const HEADER_LEN: u64 = 92;
const BLOCK: u64 = 4096;
/// The rate every SACD track has, in Hz.
const DSD64: u32 = 2_822_400;

/// The rates the view offers: the engine's multipliers of 44.1 kHz.
pub const MULTS: [u32; 3] = [128, 256, 512];

/// The view of one track at one rate: everything known without rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 128, 256 or 512.
    pub mult: u32,
    /// Channels of the track (the first version offers 2).
    pub channels: u16,
    /// Samples per channel of the DSD64 input and of the output.
    pub in_samples: u64,
    pub out_samples: u64,
    /// The output file's first 92 bytes, and its ID3 tag (the plain file's), and its size.
    pub header: [u8; 92],
    pub tag: TagBytes,
    pub size: u64,
    /// Where the tag starts: the end of the audio (`size` if there is no tag).
    pub data_end: u64,
}

/// Why a plan or a render failed.
#[derive(Debug)]
pub enum Error {
    /// The source (the plain DSF) could not be read.
    Source(String),
    /// The engine refused or failed.
    Engine(String),
    /// Cancelled by the progress callback.
    Cancelled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Source(s) => write!(f, "source: {s}"),
            Error::Engine(e) => write!(f, "engine: {e}"),
            Error::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for Error {}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn le64(b: &[u8], at: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(a)
}

/// The engine's header for `samples` samples per channel, as `DsfWriter` patches it in at the
/// end (dsd2pcm 0.3.1, `DsfWriter::finish`): reproduced here so that it is known up front.
fn header(
    channels: u16,
    rate: u32,
    channel_type: u32,
    samples: u64,
    data_len: u64,
    meta_len: u64,
) -> [u8; 92] {
    let data_end = HEADER_LEN + data_len;
    let meta_ptr = if meta_len > 0 { data_end } else { 0 };
    let mut h = Vec::with_capacity(92);
    h.extend_from_slice(b"DSD ");
    h.extend_from_slice(&28u64.to_le_bytes());
    h.extend_from_slice(&(data_end + meta_len).to_le_bytes());
    h.extend_from_slice(&meta_ptr.to_le_bytes());
    h.extend_from_slice(b"fmt ");
    h.extend_from_slice(&52u64.to_le_bytes());
    h.extend_from_slice(&1u32.to_le_bytes());
    h.extend_from_slice(&0u32.to_le_bytes());
    h.extend_from_slice(&channel_type.to_le_bytes());
    h.extend_from_slice(&u32::from(channels).to_le_bytes());
    h.extend_from_slice(&rate.to_le_bytes());
    h.extend_from_slice(&1u32.to_le_bytes());
    h.extend_from_slice(&samples.to_le_bytes());
    h.extend_from_slice(&(BLOCK as u32).to_le_bytes());
    h.extend_from_slice(&0u32.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&(12 + data_len).to_le_bytes());
    let mut out = [0u8; 92];
    out.copy_from_slice(&h);
    out
}

impl Plan {
    /// The plan for `file` (a track's plain DSF) at `mult`: from the plain file's own header and
    /// tag, which are served without decoding any audio.
    pub fn new(file: &TrackFile, mult: u32) -> Result<Plan, Error> {
        let plain = file.dsf_header().ok_or_else(|| Error::Source("not a DSF file".into()))?;
        Plan::from_header(&plain, file.trailer().clone(), mult)
    }

    /// The plan from a plain DSF's 92-byte header and its tag. Every size is computed with checked
    /// arithmetic: a header can claim any length (a hostile image), and a size that does not fit is an
    /// error here, never a wrapped number.
    pub fn from_header(plain: &[u8; 92], tag: TagBytes, mult: u32) -> Result<Plan, Error> {
        let too_long = || Error::Source("the track is too long for a view file".into());
        if !MULTS.contains(&mult) {
            return Err(Error::Source(format!("rate DSD{mult} is not offered")));
        }
        if &plain[..4] != b"DSD " || &plain[28..32] != b"fmt " {
            return Err(Error::Source("the plain file has no DSF header".into()));
        }
        let channels = le32(plain, 52);
        let rate = le32(plain, 56);
        let in_samples = le64(plain, 64);
        let channel_type = le32(plain, 48);
        if rate != DSD64 || !(1..=6).contains(&channels) || !(1..=7).contains(&channel_type) {
            return Err(Error::Source(format!(
                "unexpected DSF header: {channels} channels at {rate} Hz, type {channel_type}"
            )));
        }
        let out_samples =
            u64::try_from(u128::from(in_samples) * u128::from(mult) / 64).map_err(|_| too_long())?;
        // The engine writes whole bytes of the samples, in blocks of 4096 bytes per channel.
        let blocks = out_samples.div_ceil(8).div_ceil(BLOCK);
        let data_len = blocks
            .checked_mul(BLOCK)
            .and_then(|n| n.checked_mul(u64::from(channels)))
            .filter(|n| n.checked_add(HEADER_LEN + 12).is_some())
            .ok_or_else(too_long)?;
        let data_end = HEADER_LEN + data_len;
        let size = data_end.checked_add(tag.len() as u64).ok_or_else(too_long)?;
        let header =
            header(channels as u16, 44_100 * mult, channel_type, out_samples, data_len, tag.len() as u64);
        Ok(Plan { mult, channels: channels as u16, in_samples, out_samples, header, size, data_end, tag })
    }
}

/// Bumps when the bytes of a view file change for the same input without the engine changing
/// (the file layout around the engine's output, or the settings in `engine::options`): it is part of every cache key.
pub const VIEW_VERSION: u32 = 1;

/// Names the engine build the cache keys depend on: its version and the first 8 digits of its
/// checksum in `Cargo.lock`. A bit-exact engine gives the same bytes within a release, so a move of
/// the engine changes every key. When the bytes at a rate change with it, `ident::up_changes` moves the
/// files' time as well. `tests/upsample.rs` (`the_engine_pin_is_what_the_lock_builds`)
/// fails when this and the lock disagree, so it cannot be forgotten.
pub const ENGINE_PIN: &str = "dsd-upsample 0.5.0 52db3a9e";

/// What a mount with the view on shares: the rates offered and the cache.
pub struct Setup {
    /// The rates, in the order given.
    pub mults: Vec<u32>,
    pub cache: cache::Cache,
}

impl std::fmt::Debug for Setup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Setup(DSD{:?}, {:?})", self.mults, self.cache)
    }
}

/// One file of a view folder: the plain DSD64 DSF it is made from, at one rate.
pub struct UpFile {
    pub plain: Arc<TrackFile>,
    pub mult: u32,
    /// The plan, shared with the cache's view of the file (one copy of the tag, not two).
    pub plan: Arc<Plan>,
    view: cache::View,
    setup: Arc<Setup>,
}

impl std::fmt::Debug for UpFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "UpFile({}, DSD{}, {} bytes)", self.view.name, self.mult, self.plan.size)
    }
}

impl UpFile {
    /// The view of `plain` at `mult`; `name` is its path, for log lines. Reads no audio.
    pub fn new(plain: Arc<TrackFile>, mult: u32, name: String, setup: &Arc<Setup>) -> Result<UpFile, Error> {
        let plan = Plan::new(&plain, mult)?;
        let key = key(&plain, &plan);
        let plan = Arc::new(plan);
        let view = cache::View { key, name, plan: plan.clone(), source: Some(plain.clone()) };
        Ok(UpFile { plain, mult, plan, view, setup: setup.clone() })
    }

    /// Bytes `[offset, offset + len)`: the header and tag at once, audio when it is rendered.
    pub fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, cache::Error> {
        self.setup.cache.read(&self.view, offset, len)
    }

    /// [`UpFile::read`] into `out`, reusing its allocation.
    pub fn read_into(&self, offset: u64, len: u64, out: &mut Vec<u8>) -> Result<(), cache::Error> {
        self.setup.cache.read_into(&self.view, offset, len, out)
    }

    /// The cache key: see [`key`].
    pub fn key(&self) -> &str {
        &self.view.key
    }
}

/// The cache key of a view: a SHA-256 (64 hex digits) over everything its bytes depend on: the
/// engine pin and the view version, the rate, the plain file's header, tag and size (which hold the
/// track's length, channel type and every text item, including a `--tags` override), the image it is
/// decoded from (its path, sector count and modification time), which track and frames of it, and the
/// plain DSF layout version. Every variable-length field is length-prefixed and the others have a fixed
/// width, so two different inputs cannot give the same byte string; a disc can choose its text and
/// numbers but not a SHA-256 preimage, so it cannot steer one key onto another.
pub fn key(plain: &TrackFile, plan: &Plan) -> String {
    key_for(ENGINE_PIN, plain, plan)
}

/// [`key`] with another engine pin: for the test that a file of an older engine is never served.
#[doc(hidden)]
pub fn key_for(pin: &str, plain: &TrackFile, plan: &Plan) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"sacdfs upsample key v1\0");
    h.update(pin.as_bytes());
    h.update(VIEW_VERSION.to_be_bytes());
    h.update(plan.mult.to_be_bytes());
    h.update(plan.header);
    h.update((plan.tag.len() as u64).to_be_bytes());
    for part in plan.tag.parts() {
        h.update(part);
    }
    h.update(plain.size.to_be_bytes());
    let mtime = plain.disc.mtime.duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap_or_default();
    h.update(plain.disc.toc().sectors.to_be_bytes());
    h.update(mtime.as_secs().to_be_bytes());
    h.update(mtime.subsec_nanos().to_be_bytes());
    // Which track of the image, and exactly which frames of it (they move with `--pauses`), and the
    // version of the plain DSF layout (header and tag) the engine is fed.
    h.update([plain.area as u8, plain.number]);
    h.update(plain.start_frame.to_be_bytes());
    h.update(plain.layout.frames.to_be_bytes());
    h.update(crate::ident::DSF_VERSION.to_be_bytes());
    let p = plain.disc.path.as_os_str().as_encoded_bytes();
    h.update((p.len() as u64).to_be_bytes());
    h.update(p);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// What the options ask of the view, checked: see [`Config::check`].
#[derive(Debug, Clone)]
pub struct Config {
    /// The rates (128, 256 and/or 512), each once, in the order given.
    pub mults: Vec<u32>,
    /// The cache folder, absolute and checked.
    pub cache_dir: std::path::PathBuf,
    /// The most the cache's files may take, in bytes.
    pub cap: u64,
    /// The free space the cache must leave on its file system, in bytes.
    pub keep_free: u64,
    /// How long a read waits for a render.
    pub wait: std::time::Duration,
    /// Renders at once.
    pub renders: usize,
}

const GIB: u64 = 1 << 30;

/// Folders a cache is never put in (nor under): system folders, whatever the user wrote.
const DENIED_TREES: [&str; 10] =
    ["/proc", "/sys", "/dev", "/etc", "/boot", "/bin", "/sbin", "/lib", "/lib64", "/usr"];
/// Folders a cache is never put in itself (a folder below them is fine). The superuser's home
/// is the folder `root` of the top one: [`denied_exact`].
const DENIED_EXACT: [&str; 5] = ["/", "/var", "/run", "/tmp", "/home"];

/// What the folders above read as on macOS once their links are resolved: `/etc`, `/var` and `/tmp` are
/// links into `/private`, and `/home` is an automount of the data volume.
#[cfg(target_os = "macos")]
const DENIED_TREES_RESOLVED: [&str; 1] = ["/private/etc"];
#[cfg(not(target_os = "macos"))]
const DENIED_TREES_RESOLVED: [&str; 0] = [];
#[cfg(target_os = "macos")]
const DENIED_EXACT_RESOLVED: [&str; 3] = ["/private/var", "/private/tmp", "/System/Volumes/Data/home"];
#[cfg(not(target_os = "macos"))]
const DENIED_EXACT_RESOLVED: [&str; 0] = [];

/// Whether `p` is one of the folders a cache is never put in itself.
fn denied_exact(p: &std::path::Path) -> bool {
    DENIED_EXACT.iter().chain(DENIED_EXACT_RESOLVED.iter()).any(|d| p == std::path::Path::new(d))
        || p == std::path::Path::new("/").join("root")
}

/// Whether `p` is a system folder or below one, or one of the folders of [`denied_exact`].
fn denied(p: &std::path::Path) -> bool {
    denied_exact(p) || DENIED_TREES.iter().chain(DENIED_TREES_RESOLVED.iter()).any(|d| p.starts_with(d))
}

/// The cache folder `raw` as a path the cache may use: absolute and canonical (a link in it is
/// resolved here, once, and the cache never follows one again), and not any of: empty or with a
/// `..` component, a system folder, the mount point or below it (sacdfs would write through its own
/// mount), SOURCE or below it, or a folder above SOURCE. The folder itself is made and checked
/// by [`cachefs::CacheDir::open`]. *Why:* the process that reads hostile images writes here.
pub fn check_cache_root(
    raw: &std::path::Path,
    source: &std::path::Path,
    mountpoint: Option<&std::path::Path>,
) -> std::io::Result<std::path::PathBuf> {
    use std::io::{Error as E, ErrorKind::InvalidInput};
    use std::path::Component;
    let bad = |why: String| E::new(InvalidInput, format!("--upsample-cache {}: {why}", raw.display()));
    if raw.as_os_str().is_empty() {
        return Err(bad("empty".into()));
    }
    if raw.components().any(|c| c == Component::ParentDir) {
        return Err(bad("a path with .. in it is not accepted: give the folder itself".into()));
    }
    let abs = std::path::absolute(raw).map_err(|e| bad(e.to_string()))?;
    let canon = crate::serve::canonical_prefix(&abs);
    // The path as written and as its links resolve: either may name a system folder.
    if denied(&abs) || denied(&canon) {
        return Err(bad(format!("{} is a system folder: choose a folder of its own", canon.display())));
    }
    if let Some(m) = mountpoint {
        if canon.starts_with(m) {
            return Err(bad(format!(
                "it is inside the mount point {}: sacdfs would write it through its own mount",
                m.display()
            )));
        }
    }
    if canon.starts_with(source) || source.starts_with(&canon) {
        return Err(bad(format!("it and SOURCE {} must be separate folders", source.display())));
    }
    Ok(canon)
}

impl Config {
    /// Builds the configuration from the options' values: the rates are deduplicated, the cache folder
    /// checked ([`check_cache_root`]); `default_parent` (the seek index folder) is where `upsample`
    /// goes when `--upsample-cache` is not given, and without either the view is refused.
    #[allow(clippy::too_many_arguments)]
    pub fn check(
        rates: &[u32],
        cache: Option<&std::path::Path>,
        default_parent: Option<&std::path::Path>,
        cache_gb: u64,
        keep_free_gb: u64,
        wait_s: u64,
        renders: usize,
        source: &std::path::Path,
        mountpoint: Option<&std::path::Path>,
    ) -> std::io::Result<Config> {
        let mut mults = Vec::new();
        for &r in rates {
            if !MULTS.contains(&r) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("--upsample: DSD{r} is not offered"),
                ));
            }
            if !mults.contains(&r) {
                mults.push(r);
            }
        }
        let raw = match (cache, default_parent) {
            (Some(c), _) => c.to_owned(),
            (None, Some(p)) => p.join("upsample"),
            (None, None) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "--upsample needs a cache folder: give --upsample-cache DIR (the seek index cache is off or has no folder)",
                ));
            }
        };
        let cache_dir = check_cache_root(&raw, source, mountpoint)?;
        let cap = cache_gb.checked_mul(GIB).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "--upsample-cache-gb: too large")
        })?;
        let keep_free = keep_free_gb.checked_mul(GIB).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "--upsample-keep-free-gb: too large")
        })?;
        Ok(Config { mults, cache_dir, cap, keep_free, wait: std::time::Duration::from_secs(wait_s), renders })
    }
}

/// Opens the cache and makes what a mount with the view shares. The view is refused here, with the
/// reason, if its cache cannot be set up (folder not ours or not private, not enough free space), or on
/// a platform without the engine.
pub fn setup(cfg: &Config, engine: &Arc<crate::engine::Engine>) -> std::io::Result<Arc<Setup>> {
    #[cfg(any(
        all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
        target_os = "macos",
        all(windows, target_arch = "x86_64", feature = "win-cachefs")
    ))]
    {
        let renderer = Arc::new(EngineRenderer { engine: engine.clone() });
        let limits = cache::Limits::new(cfg.cap, cfg.keep_free);
        let c = cache::Cache::open(&cfg.cache_dir, limits, cfg.wait, cfg.renders, renderer)?;
        let free = c.free_bytes()?;
        // Room for at least one file beside the free space to leave: else nothing could ever render.
        let need = cfg.keep_free.saturating_add(GIB);
        if free < need {
            return Err(std::io::Error::other(format!(
                "--upsample-cache {}: {free} bytes are free on its file system, less than the {need} the view needs ({} to keep free and 1 GiB for a file)",
                cfg.cache_dir.display(),
                cfg.keep_free
            )));
        }
        log::info!(
            "upsampled view on: {} (DSD{}), cache {} up to {} bytes, keeping {} free, {} render(s) at once, reads wait up to {} s",
            if cfg.mults.len() == 1 { "one rate" } else { "rates" },
            cfg.mults.iter().map(u32::to_string).collect::<Vec<_>>().join(", DSD"),
            cfg.cache_dir.display(),
            cfg.cap,
            cfg.keep_free,
            cfg.renders,
            cfg.wait.as_secs()
        );
        Ok(Arc::new(Setup { mults: cfg.mults.clone(), cache: c }))
    }
    #[cfg(not(any(
        all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
        target_os = "macos",
        all(windows, target_arch = "x86_64", feature = "win-cachefs")
    )))]
    {
        let _ = (cfg, engine);
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "--upsample is only available on Linux (x86_64 and aarch64) and macOS in this version",
        ))
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::path::Path;

    fn canon(p: &Path) -> std::path::PathBuf {
        p.canonicalize().unwrap()
    }

    #[test]
    fn a_cache_root_is_checked_before_anything_is_made() {
        let d = tempfile::tempdir().unwrap();
        let top = canon(d.path());
        let source = top.join("music");
        let mount = top.join("mnt");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&mount).unwrap();
        let ok = |p: &Path| check_cache_root(p, &source, Some(&mount));
        // Good: a folder of its own (not yet made), absolute or relative to here.
        assert_eq!(ok(&top.join("cache")).unwrap(), top.join("cache"));
        assert_eq!(ok(&top.join("a/b/c")).unwrap(), top.join("a/b/c"));
        // Hostile or foolish values: each refused, and nothing was created.
        let refused = [
            "",
            "/",
            "/proc",
            "/proc/self",
            "/sys/kernel",
            "/dev",
            "/dev/shm",
            "/etc",
            "/etc/sacdfs",
            "/boot",
            "/usr",
            "/usr/local/x",
            "/bin",
            "/lib64",
            "/var",
            "/run",
            "/tmp",
            "/home",
            "..",
            "a/../b",
            "/tmp/../etc",
        ];
        for r in refused {
            assert!(ok(Path::new(r)).is_err(), "{r:?} was accepted");
        }
        // The superuser's home, built from its parts (the same folder as the list above names).
        let su_home = Path::new("/").join("root");
        assert!(ok(&su_home).is_err(), "{su_home:?} was accepted");
        // The mount point, below it, SOURCE, below it, and a folder above SOURCE.
        assert!(ok(&mount).is_err() && ok(&mount.join("x")).is_err());
        assert!(ok(&source).is_err() && ok(&source.join(".cache")).is_err());
        assert!(ok(&top).is_err(), "a folder above SOURCE");
        // A link is resolved once, here: one to /etc is /etc.
        let link = top.join("link");
        std::os::unix::fs::symlink("/etc", &link).unwrap();
        assert!(ok(&link).is_err() && ok(&link.join("x")).is_err());
        assert!(!top.join("cache").exists() && !top.join("a").exists());
    }

    /// A header can claim any length: the plan is exact for sane ones and an error, never a wrapped
    /// size, for the ones that do not fit.
    #[test]
    fn the_size_plan_uses_checked_arithmetic() {
        let mut h = [0u8; 92];
        h[..4].copy_from_slice(b"DSD ");
        h[28..32].copy_from_slice(b"fmt ");
        h[48..52].copy_from_slice(&2u32.to_le_bytes());
        h[52..56].copy_from_slice(&2u32.to_le_bytes());
        h[56..60].copy_from_slice(&2_822_400u32.to_le_bytes());
        let with = |samples: u64| {
            let mut x = h;
            x[64..72].copy_from_slice(&samples.to_le_bytes());
            Plan::from_header(&x, vec![0; 100].into(), 256)
        };
        // 1 second of DSD64 stereo: 4 times as many samples out, whole blocks of 4096 bytes per channel.
        let p = with(2_822_400).unwrap();
        assert_eq!(p.out_samples, 2_822_400 * 4);
        let bytes = (2_822_400u64 * 4).div_ceil(8);
        let data = bytes.div_ceil(4096) * 4096 * 2;
        assert_eq!((p.data_end, p.size), (92 + data, 92 + data + 100));
        // Nothing at all, and the largest that fits.
        assert_eq!(with(0).unwrap().size, 92 + 100);
        // Hostile: more samples than the file could ever have, up to the largest number.
        for samples in [u64::MAX, u64::MAX / 2, u64::MAX / 4, (u64::MAX / 256) * 8] {
            if let Ok(p) = with(samples) {
                // If it fits it is exact and consistent; it must never have wrapped.
                assert!(
                    p.size > p.data_end && p.data_end > 92 && p.out_samples / 8 * 2 <= p.size,
                    "{samples}: {p:?}"
                );
            }
        }
        assert!(with(u64::MAX).is_err(), "a claim of u64::MAX samples is refused");
        // Other hostile headers: wrong magic, rate, channels, channel type, rate not offered.
        let mut bad = h;
        bad[0] = b'X';
        assert!(Plan::from_header(&bad, TagBytes::default(), 128).is_err());
        for (at, v) in [(56, 5_644_800u32), (52, 0), (52, 7), (48, 0), (48, 8)] {
            let mut x = h;
            x[at..at + 4].copy_from_slice(&v.to_le_bytes());
            assert!(Plan::from_header(&x, TagBytes::default(), 128).is_err(), "{at} = {v}");
        }
        assert!(
            Plan::from_header(&h, TagBytes::default(), 64).is_err()
                && Plan::from_header(&h, TagBytes::default(), 1024).is_err()
        );
    }

    #[test]
    fn the_configuration_dedupes_rates_and_needs_a_folder() {
        let d = tempfile::tempdir().unwrap();
        let top = canon(d.path());
        let source = top.join("music");
        std::fs::create_dir_all(&source).unwrap();
        let cfg = |rates: &[u32], cache: Option<&Path>, parent: Option<&Path>, gb: u64| {
            Config::check(rates, cache, parent, gb, 1, 120, 1, &source, None)
        };
        let c = cfg(&[256, 128, 256], Some(&top.join("c")), None, 10).unwrap();
        assert_eq!(c.mults, [256, 128]);
        assert_eq!((c.cap, c.keep_free, c.renders), (10 << 30, 1 << 30, 1));
        // The default is `upsample` in the seek index cache's folder; with neither, refused.
        assert_eq!(cfg(&[128], None, Some(&top.join("idx")), 1).unwrap().cache_dir, top.join("idx/upsample"));
        assert!(cfg(&[128], None, None, 1).unwrap_err().to_string().contains("needs a cache folder"));
        // A rate that is not offered, and a size that overflows.
        assert!(cfg(&[64], Some(&top.join("c")), None, 1).is_err());
        assert!(cfg(&[128], Some(&top.join("c")), None, u64::MAX).is_err());
    }
}
