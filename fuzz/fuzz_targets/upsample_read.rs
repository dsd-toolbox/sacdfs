// SPDX-License-Identifier: GPL-3.0-or-later

//! The upsampled view's read path: `UpFile::read` at any offset and length, through the cache and the
//! engine, over damaged images. A read either fails (the render failed, the cache refused the file as too
//! large, the wait ran out) or returns as many bytes as the file has from its offset, up to the length
//! asked, and exactly the bytes of the same file read whole through a fresh cache that was never
//! given up or evicted: so that no stale cache file, no half-rendered range and no other file's bytes
//! can show through. A read that the reference can serve and the cache, with room, cannot is a finding.
//! The run is under libFuzzer's memory limits (`fuzz/run.sh`: `-rss_limit_mb`, and its default
//! `-malloc_limit_mb`), so an input that makes the view allocate far beyond its size is a finding too
//! (memory-testing standard, test 4).
//!
//! Input: a byte choosing a corpus image (plain DSD or DST), a byte of settings, then two fields separated
//! by [`SEP`](sacdfs_fuzz::SEP):
//! - the reads, 9 bytes each: the file (an index into the view's files), flags (bit 0: the offset counts
//!   back from the file's end; bit 1: a long read, up to 2 MiB, else up to 128 KiB), the offset (u32,
//!   little-endian) and the length (u24, little-endian);
//! - damage to the image, 6 bytes each: an offset (u32, little-endian, wrapped to the image), a count and a
//!   byte: `count` bytes from the offset are set to the byte.
//!
//! Settings: bit 0 the rate (DSD128 or DSD256), bits 1-2 the cache's cap (1 GiB, 300 KiB, 100 KiB or 1000
//! bytes: the smaller ones make every read evict, then refuse). Only on Linux x86-64, the engine's platform.

#![no_main]

use libfuzzer_sys::fuzz_target;

#[cfg(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos"
))]
mod imp {
    use std::path::PathBuf;
    use std::sync::{Arc, OnceLock};
    use std::time::{Duration, Instant};

    use sacdfs::engine::Engine;
    use sacdfs::tree::{Node, ROOT, SourceDir, Tree};
    use sacdfs::upsample::cache::{Cache, Limits};
    use sacdfs::upsample::{EngineRenderer, Setup, UpFile};
    use sacdfs_fuzz::{fields, scratch_dir};

    const IMAGES: [&[u8]; 2] = [
        include_bytes!("../../tests/corpus/images/dsd-stereo-mch-2048.iso"),
        include_bytes!("../../tests/corpus/images/dst-features-2ch-6ch.iso"),
    ];
    const MAX_READS: usize = 12;
    const MAX_PATCHES: usize = 64;
    /// Once an input has run this long, the rest of its reads are left out. *Why:* a render takes about
    /// half a second here, ten times that beside other jobs, and 12 reads can ask for more renders than fit
    /// in libFuzzer's 30 s for one input (#1162). One read that hangs is still a timeout.
    const READS_FOR: Duration = Duration::from_secs(5);
    const MAX_LEN: u64 = 1 << 21;
    const SHORT_LEN: u64 = 1 << 17;
    const CAPS: [u64; 4] = [1 << 30, 300 << 10, 100 << 10, 1000];

    fn dir() -> &'static PathBuf {
        static D: OnceLock<PathBuf> = OnceLock::new();
        D.get_or_init(|| scratch_dir("upsample_read"))
    }

    fn engine() -> Arc<Engine> {
        static E: OnceLock<Arc<Engine>> = OnceLock::new();
        E.get_or_init(|| Arc::new(Engine::new(2, 4 << 20).unwrap_or_else(|e| panic!("an engine: {e}"))))
            .clone()
    }

    fn u32_at(b: &[u8]) -> u32 {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }

    /// A tree over `dir()` with the view on, its cache in `cache`, and the view's files in name order.
    fn view(
        cache: &std::path::Path,
        limits: Limits,
        wait: Duration,
        mult: u32,
    ) -> Option<(Tree, Vec<Arc<UpFile>>, Cache)> {
        let c = Cache::open(cache, limits, wait, 1, Arc::new(EngineRenderer { engine: engine() })).ok()?;
        let setup = Arc::new(Setup { mults: vec![mult], cache: c.clone() });
        let tree = Tree::new(SourceDir::scan(dir()).ok()?).with_upsample(Some(setup));
        let mut files = Vec::new();
        for image in tree.children(ROOT)?.iter().filter(|e| e.is_dir) {
            for folder in tree.children(image.ino).unwrap_or_default().iter().filter(|e| e.is_dir) {
                if !folder.name.to_string_lossy().contains("[DSD") {
                    continue;
                }
                let mut names: Vec<_> = tree.children(folder.ino).unwrap_or_default().to_vec();
                names.sort_by(|a, b| a.name.cmp(&b.name));
                for f in names {
                    if let Some(Node::Up(u)) = tree.get(f.ino).as_deref() {
                        files.push(u.clone());
                    }
                }
            }
        }
        Some((tree, files, c))
    }

    pub fn run(data: &[u8]) {
        let [Some(&pick), Some(&settings)] = [data.first(), data.get(1)] else { return };
        let [ops, damage] = fields::<2>(&data[2..]);
        let (mult, cap) = (if settings & 1 == 0 { 128 } else { 256 }, CAPS[usize::from(settings >> 1 & 3)]);
        let mut image = IMAGES[usize::from(pick) % IMAGES.len()].to_vec();
        let n = image.len();
        for p in damage.chunks_exact(6).take(MAX_PATCHES) {
            let at = u32_at(p) as usize % n;
            let end = (at + usize::from(p[4])).min(n);
            image[at..end].fill(p[5]);
        }
        let img = dir().join("x.iso");
        if std::fs::write(&img, &image).is_err() {
            return;
        }
        let (work, refd) = (dir().join("cache"), dir().join("ref"));
        for d in [&work, &refd] {
            let _ = std::fs::remove_dir_all(d);
        }
        let room = cap == CAPS[0];
        let Some((tree, files, cache)) = view(
            &work,
            Limits::new(cap, 0).with_idle(Duration::from_millis(200)).with_grace(Duration::from_millis(20)),
            // With room a read must wait for its render (a failure is a finding); with a small cap a read
            // that cannot be served is allowed to run out of time, and a long wait only starves the fuzzer
            // (a unit took 392 s: 12 reads of 30 s each).
            if room { Duration::from_secs(30) } else { Duration::from_millis(500) },
            mult,
        ) else {
            return;
        };
        let Some((rtree, rfiles, rcache)) =
            view(&refd, Limits::new(1 << 30, 0), Duration::from_secs(60), mult)
        else {
            return;
        };
        assert_eq!(files.len(), rfiles.len(), "the same image gave different views");
        if !files.is_empty() {
            let mut whole: Vec<Option<Option<Vec<u8>>>> = vec![None; files.len()];
            let start = Instant::now();
            for op in ops.chunks_exact(9).take(MAX_READS) {
                if start.elapsed() > READS_FOR {
                    break;
                }
                let i = usize::from(op[0]) % files.len();
                let size = files[i].plan.size;
                let raw = u64::from(u32_at(&op[2..6]));
                let offset =
                    if op[1] & 1 != 0 { size.saturating_sub(raw % (1 << 20)) } else { raw % (size + 4096) };
                let len = u64::from(u32::from_le_bytes([op[6], op[7], op[8], 0]))
                    % if op[1] & 2 != 0 { MAX_LEN } else { SHORT_LEN };
                let want = whole[i].get_or_insert_with(|| rfiles[i].read(0, size).ok()).as_ref();
                match (files[i].read(offset, len), want) {
                    (Ok(got), Some(w)) => {
                        let expected = len.min(size.saturating_sub(offset));
                        assert_eq!(got.len() as u64, expected, "file {i}: {offset}+{len} of {size}");
                        // A read that starts at or past the end (offsets run to the size plus 4 KiB) is empty:
                        // nothing of the reference to compare, and its slice would start past its end.
                        assert!(
                            expected == 0 || got[..] == w[offset as usize..(offset + expected) as usize],
                            "file {i}: {offset}+{len}: not the bytes of a whole fresh render"
                        );
                        // The reference is the whole file, as long as the plan says.
                        assert_eq!(
                            w.len() as u64,
                            size,
                            "file {i}: the whole fresh render is not the plan's size"
                        );
                    }
                    (Ok(_), None) => panic!(
                        "file {i}: {offset}+{len}: served by the cache, and the reference render failed"
                    ),
                    // A refusal, a failed render or a wait that ran out: allowed with a small cap; with room
                    // and a reference that rendered, a failure is a finding.
                    (Err(e), Some(_)) if room => panic!(
                        "file {i}: {offset}+{len}: the read failed ({e}) with room and a reference that rendered"
                    ),
                    (Err(_), _) => {}
                }
            }
        }
        tree.close_upsample();
        rtree.close_upsample();
        drop((cache, rcache));
        let _ = std::fs::remove_file(&img);
    }
}

fuzz_target!(|data: &[u8]| {
    #[cfg(any(
        all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
        target_os = "macos"
    ))]
    imp::run(data);
    #[cfg(not(any(
        all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
        target_os = "macos"
    )))]
    let _ = data;
});
