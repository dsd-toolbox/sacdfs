// SPDX-License-Identifier: GPL-3.0-or-later

//! The upsampled view's memory, counted exactly in this process by dhat-rs (the memory-testing
//! standard): N cycles of tree + cache + engine, each doing everything the view does, then dropping
//! it all; after the warm-up the live heap must stay flat.
//!
//! A cycle: list the view folders, read headers and tags (no render), render every track of a
//! corpus image at both rates from an empty cache folder and read it whole, reopen the cache on the
//! same folder (the files are adopted and verified) and read again, and the failure paths: a render
//! that fails, a render cancelled by a close, a read that waits out its limit, a file the cache
//! refuses as too large, and hostile (malformed) corpus images listed and read through the view.
//!
//! **The positive control** runs in the same process: a deliberate leak in the same cycle must make
//! the checker fail, and a clean series must pass; without it a passing test would prove nothing.
//!
//! **Margins** (fixed from three calibration runs; the runs and the bisection of the first gate are in
//! the view's memory-gate evidence): see
//! [`MAPPED_SLACK_KB`] and [`PEAK_BYTES`]. Needs no FUSE: the view's tree and cache are driven directly.
//! One test in the file: dhat allows one profiler per process.

#![cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use sacdfs::engine::Engine;
use sacdfs::tree::{Node, ROOT, SourceDir, Tree};
use sacdfs::upsample::cache::{Cache, Limits, Renderer, View, WriteSeek};
use sacdfs::upsample::{EngineRenderer, Error as RenderError, Setup};

use common::*;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Cycles; the first two are the warm-up (process-wide state set up once: the rayon pool, thread
/// stacks' bookkeeping, the handle cache's map).
const CYCLES: usize = 8;

// There is NO margin on the live heap: after the warm-up (the first two cycles, which take the one-time
// allocations: the rayon pool, the handle cache's map) the level after every cycle must be the SAME number
// of bytes (the memory-testing standard, test 1). Three calibration runs and the bisection of the first
// gate (2026-11-26, on the gate host) showed every difference in the older series was the gate's own: a `Vec` of
// samples that grew while it was filled (4, 8, 16 elements: +32 and +64 bytes, which the referee counts as
// the program's), now allocated at full size. The smallest leak this condition can see is 1 byte per cycle.

/// How far the mapped size (`VmSize`, kB) may range over the measured part of the series in one open cache.
/// Not exact by nature: with one malloc arena it moves by about +-8,000 kB in every run as malloc's mappings
/// come and go (3 calibration runs: ranges 8,580 kB, 8,300 kB, 8,500 kB); the margin is 3 x the largest,
/// rounded: 32 MiB. A render thread kept for the life of the daemon keeps its 2 MiB stack mapped (20 finished
/// threads nobody joined added 368,000 kB in a measurement), so a thread kept per conversion is seen after 16
/// conversions at the latest, and the cache's own count of held threads is checked exactly as well.
const MAPPED_SLACK_KB: u64 = 32_768;

/// The highest the live heap may get during the clean cycles (the engine's buffers of one render
/// at a time, the cache's, the tree's), in bytes. Fixed from the same three runs: peaks of
/// 23,096,392, 21,521,976 and 21,514,592; twice the highest, rounded. A cap that no longer holds
/// in peak is a failure, not a slow test.
const PEAK_BYTES: u64 = 48_000_000;

/// The malformed corpus images the cycle drives through the view.
const HOSTILE: [&str; 4] = ["audio-random", "dst-garbage-frames", "dsd-wrong-size", "dsd-channels-mismatch"];
const GOOD: &str = "dsd-stereo-mch-2048";

/// A renderer that fails after writing a little, as a broken source would.
struct Failing;
impl Renderer for Failing {
    fn render(
        &self,
        _: &View,
        sink: &mut dyn WriteSeek,
        _: &mut dyn FnMut(u64, u64) -> bool,
    ) -> Result<String, RenderError> {
        let _ = sink.write_all(&[0u8; 4_000]);
        Err(RenderError::Source("injected failure".into()))
    }
}

/// A renderer that never finishes by itself: it runs until it is cancelled.
struct Endless;
impl Renderer for Endless {
    fn render(
        &self,
        _: &View,
        _: &mut dyn WriteSeek,
        progress: &mut dyn FnMut(u64, u64) -> bool,
    ) -> Result<String, RenderError> {
        while progress(0, 1) {
            std::thread::sleep(Duration::from_millis(2));
        }
        Err(RenderError::Cancelled)
    }
}

fn private(dir: &std::path::Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
}

fn view_files(tree: &Tree) -> Vec<Arc<sacdfs::upsample::UpFile>> {
    let mut out = Vec::new();
    let Some(top) = tree.children(ROOT) else { return out };
    for image in top.iter().filter(|e| e.is_dir) {
        for folder in tree.children(image.ino).unwrap_or_default().iter().filter(|e| e.is_dir) {
            if !folder.name.to_string_lossy().contains("[DSD") {
                continue;
            }
            for f in tree.children(folder.ino).unwrap_or_default().iter() {
                if let Some(Node::Up(u)) = tree.get(f.ino).as_deref().map(|n| match n {
                    Node::Up(u) => Node::Up(u.clone()),
                    _ => Node::Up(unreachable_up()),
                }) {
                    out.push(u);
                }
            }
        }
    }
    out
}

fn unreachable_up() -> Arc<sacdfs::upsample::UpFile> {
    panic!("a file of a view folder that is not a view file")
}

fn read_whole(f: &sacdfs::upsample::UpFile) -> Result<usize, String> {
    let mut at = 0;
    while at < f.plan.size {
        let d = f.read(at, 1 << 20).map_err(|e| e.to_string())?;
        if d.is_empty() {
            return Err("short read".into());
        }
        at += d.len() as u64;
    }
    Ok(at as usize)
}

/// Bytes the small-leak controls keep per cycle (0: none): leaks far below the 2304-byte block of the old dip.
static SMALL_LEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// One cycle; everything it makes is dropped before it returns.
fn cycle(root: &std::path::Path, images: &[(String, std::path::PathBuf)], leak: bool) {
    let engine = Arc::new(Engine::new(2, 1 << 22).unwrap());
    let cache_dir = root.join("cache");
    let _ = std::fs::remove_dir_all(&cache_dir);
    private(&cache_dir);
    let limits = Limits::new(1 << 30, 0);
    let open = |renderer: Arc<dyn Renderer>, wait_ms: u64, limits: Limits| {
        Cache::open(&cache_dir, limits, Duration::from_millis(wait_ms), 1, renderer).unwrap()
    };
    for (id, img) in images {
        let good = id == GOOD;
        // Fresh folder: headers, tags and listing render nothing; then every track is rendered.
        let cache = open(Arc::new(EngineRenderer { engine: engine.clone() }), 30_000, limits);
        let setup = Arc::new(Setup { mults: vec![128, 256], cache: cache.clone() });
        let tree = Tree::new(SourceDir::scan(img).unwrap()).with_upsample(Some(setup));
        let files = view_files(&tree);
        for f in &files {
            f.read(0, 92).unwrap();
            f.read(f.plan.data_end, 64).unwrap();
        }
        if good {
            assert!(!files.is_empty());
            assert!(std::fs::read_dir(&cache_dir).unwrap().next().is_none(), "looking rendered something");
            for f in &files {
                read_whole(f).unwrap();
            }
        } else {
            // Hostile images: whatever the view does (serves, refuses), it must not leak.
            for f in &files {
                let _ = read_whole(f);
            }
        }
        tree.close_upsample();
        drop((files, tree, cache));
        if good {
            // Reopened on the same folder: the files are adopted and checked against their digests.
            let cache = open(Arc::new(EngineRenderer { engine: engine.clone() }), 30_000, limits);
            let setup = Arc::new(Setup { mults: vec![128, 256], cache: cache.clone() });
            let tree = Tree::new(SourceDir::scan(img).unwrap()).with_upsample(Some(setup));
            for f in view_files(&tree) {
                read_whole(&f).unwrap();
            }
            tree.close_upsample();
        }
        let _ = std::fs::remove_dir_all(&cache_dir);
        private(&cache_dir);
    }
    // Failure paths, on the good image's first view file.
    let (_, img) = images.iter().find(|(id, _)| id == GOOD).unwrap();
    for renderer in [Arc::new(Failing) as Arc<dyn Renderer>, Arc::new(Endless)] {
        let cache = open(renderer, 80, limits);
        let setup = Arc::new(Setup { mults: vec![128], cache: cache.clone() });
        let tree = Tree::new(SourceDir::scan(img).unwrap()).with_upsample(Some(setup));
        let f = view_files(&tree).remove(0);
        // A failed render errors, a cancelled one waits out its limit and times out; both leave nothing.
        assert!(f.read(f.plan.data_end - 1000, 10).is_err());
        let _ = f.read(f.plan.data_end - 1000, 10);
        tree.close_upsample();
        assert!(
            std::fs::read_dir(&cache_dir).unwrap().next().is_none(),
            "a failed or cancelled render left a file"
        );
    }
    // Too large for the cache: refused at once.
    let tiny = Limits::new(1000, 0);
    let cache = open(Arc::new(EngineRenderer { engine: engine.clone() }), 80, tiny);
    let setup = Arc::new(Setup { mults: vec![256], cache });
    let tree = Tree::new(SourceDir::scan(img).unwrap()).with_upsample(Some(setup));
    let f = view_files(&tree).remove(0);
    assert!(f.read(f.plan.data_end - 1000, 10).is_err());
    tree.close_upsample();
    // What the engine keeps for the next reader in process-wide pools (decoders, converters, reply buffers: bounded
    // by the most readers that were ever at work at once, so a busy host can raise it once, in any cycle) is given
    // back, as an idle daemon does (#150): the heap this gate reads is then the same however the threads overlapped.
    engine.release_if_idle(Duration::ZERO);
    sacdfs::track::drop_read_buffers();
    // The small positive controls: a few bytes that are never freed, once per cycle.
    let small = SMALL_LEAK.load(std::sync::atomic::Ordering::SeqCst);
    if small > 0 {
        std::mem::forget(vec![1u8; small]);
    }
    // The positive control: a buffer that is never freed, once per cycle.
    if leak {
        std::mem::forget(vec![1u8; 4 << 10]);
        // And a thread that is never joined, as a render thread kept for ever would be.
        std::thread::spawn(std::thread::park);
        // And a thread that finished and was never joined, as `State.threads` held them before review 1:
        // `Threads` does not count it, its stack stays mapped.
        UNJOINED.lock().unwrap().push(std::thread::spawn(|| {}));
    }
}

/// Lets crossbeam-epoch free what it keeps back. Rayon's queues (crossbeam-deque) reclaim memory lazily: a thread
/// that pins the epoch leaves a 2072-byte `Local` and, when it exits, a 2304-byte sealed bag in the global queue;
/// both are freed only by a later `collect`, whenever some thread next pins and the epoch has advanced twice. The
/// engine's pool threads exit when an engine is dropped, at the end of every cycle, so the heap this gate reads
/// held 0 or 1 such block (2304 bytes) depending on when the last collect ran: the "one cycle 2304 bytes lower"
/// that failed the exact check on a lab host (cycle 5) and on GitHub's runners (cycle 6, twice). The dip was
/// never a leak (it is below the level of every other cycle, and the next cycle is back at it); a 4 KiB leak
/// per cycle is still seen by the positive control. Flushing from the test thread advances the epoch and frees
/// the garbage (a dead thread's `Local` takes several epochs: eight flushes still left it freed in every second
/// cycle only), so the level is the same in every cycle without any slack in the check.
fn collect_epoch_garbage() {
    for _ in 0..64 {
        crossbeam_epoch::pin().flush();
    }
}

/// The live heap once the threads of the cycle are gone: the lowest of a few samples.
fn settled_bytes() -> u64 {
    let mut low = u64::MAX;
    for _ in 0..7 {
        std::thread::sleep(Duration::from_millis(100));
        collect_epoch_garbage();
        low = low.min(dhat::HeapStats::get().curr_bytes as u64);
    }
    low
}

/// A number from `/proc/self/status`: `Threads` (a count) or `VmSize` (the mapped size, kB). The heap
/// referee does not see thread stacks, which are mapped memory: a render thread that is never joined
/// holds its stack for the life of the process.
fn proc_status(key: &str) -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = s.lines().find(|l| l.starts_with(key)).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// The names of the process's threads (`/proc/self/task/*/comm`), sorted, as `name:count` pairs: for the
/// message of a thread-count check that fails, to tell which thread was the extra one. Read only, no condition.
fn thread_names() -> String {
    let mut by_name = std::collections::BTreeMap::<String, usize>::new();
    if let Ok(dir) = std::fs::read_dir("/proc/self/task") {
        for t in dir.flatten() {
            let name = std::fs::read_to_string(t.path().join("comm")).unwrap_or_default();
            *by_name.entry(name.trim().to_string()).or_default() += 1;
        }
    }
    by_name.iter().map(|(n, c)| format!("{n}:{c}")).collect::<Vec<_>>().join(" ")
}

/// The thread count with the exits that are under way finished (on a host loaded with many times its CPUs a
/// thread that has been joined or has finished its work is gone from `/proc` tens of ms or seconds later).
/// With a `base`, a count above it is read again for up to [`SETTLE`]: a thread that is held never goes away, so
/// a leak still shows. Without one (the baseline sample), the lowest count seen until no lower one has come for
/// [`SETTLE_QUIET`].
fn threads_settled(base: Option<u64>) -> u64 {
    let mut count = proc_status("Threads:");
    let start = std::time::Instant::now();
    match base {
        Some(b) => {
            while count > b && start.elapsed() < SETTLE {
                std::thread::sleep(Duration::from_millis(5));
                count = proc_status("Threads:");
            }
        }
        None => {
            let mut since = std::time::Instant::now();
            while start.elapsed() < SETTLE && since.elapsed() < SETTLE_QUIET {
                std::thread::sleep(Duration::from_millis(5));
                let c = proc_status("Threads:");
                if c < count {
                    count = c;
                    since = std::time::Instant::now();
                }
            }
        }
    }
    count
}

/// How long the baseline thread count must hold without a lower reading to be taken.
const SETTLE_QUIET: Duration = Duration::from_millis(500);

/// Whether a series of readings is EXACTLY flat after its second: every one equals the second.
fn flat(series: &[u64]) -> bool {
    series[1..].iter().all(|&b| b == series[1])
}

/// Bytes the live heap may range over the measured part of the series under coverage only (the doubling of
/// `Traffic::heads` is 1120 bytes in all, plus a thread name): 70 conversions of a 4 KiB leak add 280 KiB.
const COVERAGE_BAND: u64 = 4096;

/// How long a thread count above the baseline is read again before it is taken as a sample (an exiting render
/// thread goes within this on a loaded host; a kept one does not).
const SETTLE: Duration = Duration::from_secs(5);

/// The least time between two conversions of the series in one open cache (see `conversions_in_one_cache`).
const PACE: Duration = Duration::from_millis(100);

/// Conversions the series in one open cache takes before it is read: the one-time allocations and the
/// capacity of the engine's list of recent head reads (21 entries at most at `PACE`, 32 capacity).
const WARMUP: usize = 30;

/// Threads that finished and are never joined (the positive control of the stack count).
static UNJOINED: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(Vec::new());

/// A renderer that leaks 4 KiB per render: the control of the series in one open cache.
struct LeakyEngine(EngineRenderer);
impl Renderer for LeakyEngine {
    fn render(
        &self,
        v: &View,
        sink: &mut dyn WriteSeek,
        p: &mut dyn FnMut(u64, u64) -> bool,
    ) -> Result<String, RenderError> {
        let r = self.0.render(v, sink, p);
        std::mem::forget(vec![1u8; 4 << 10]);
        // And a finished thread nobody joins, as the cache held its render threads before review 1.
        UNJOINED.lock().unwrap().push(std::thread::spawn(|| {}));
        r
    }
}

/// `n` conversions, each a full render of a view file, in ONE open cache: two files of one track (DSD128 and
/// DSD256) read alternately in a cache that holds only one, so each read evicts the other and renders again.
/// Returns, after each conversion, the live heap, the thread count and the number of thread stacks mapped.
fn conversions_in_one_cache(
    root: &std::path::Path,
    img: &std::path::Path,
    leak: bool,
    n: usize,
) -> (Vec<u64>, Vec<u64>, Vec<u64>, usize, Vec<String>) {
    let engine = Arc::new(Engine::new(2, 1 << 22).unwrap());
    // How big the files are: the cache gets room for one of them only.
    let plain = Tree::new(SourceDir::scan(img).unwrap());
    // The same track the pair below is made of: the lowest-numbered stereo DSF file.
    let (_, file) = plain
        .all_files()
        .into_iter()
        .filter(|(_, f)| f.format() == sacdfs::track::Format::Dsf && f.layout.channels == 2)
        .min_by_key(|(_, f)| f.number)
        .unwrap();
    let sizes = [128, 256].map(|m| sacdfs::upsample::Plan::new(&file, m).unwrap().size);
    drop(plain);
    let dir = root.join("series");
    let _ = std::fs::remove_dir_all(&dir);
    private(&dir);
    let renderer: Arc<dyn Renderer> = if leak {
        Arc::new(LeakyEngine(EngineRenderer { engine: engine.clone() }))
    } else {
        Arc::new(EngineRenderer { engine: engine.clone() })
    };
    let cache =
        Cache::open(&dir, Limits::new(sizes[0].max(sizes[1]) + 1, 0), Duration::from_secs(60), 1, renderer)
            .unwrap();
    let setup = Arc::new(Setup { mults: vec![128, 256], cache: cache.clone() });
    let tree = Tree::new(SourceDir::scan(img).unwrap()).with_upsample(Some(setup));
    // The same track at both rates: the first file of each view folder.
    let mut files = view_files(&tree);
    files.sort_by_key(|f| (f.mult, f.plain.number));
    let first = files.iter().find(|f| f.mult == 128).unwrap().plain.number;
    let pair: Vec<_> = files.into_iter().filter(|f| f.plain.number == first).collect();
    assert_eq!(pair.len(), 2);
    let (mut heap, mut threads, mut mapped) =
        (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    let mut names = Vec::with_capacity(n);
    let mut max_held = 0;
    let mut next = std::time::Instant::now();
    for k in 0..n {
        // Paced: one conversion per PACE at most. The engine keeps a list of the heads read in the last 2 s
        // (`Traffic::heads`, 40 bytes each, pruned by time): its capacity is the high-water mark of heads read
        // inside one 2 s window, a bounded structure that is not a leak but moves the live heap in steps
        // while it grows (+160, +320, +640, +1280 bytes seen with conversions 50 ms apart). At PACE apart there
        // are at most 21 in a window, capacity 32, reached in the first 25 conversions: WARMUP.
        next += PACE;
        read_whole(&pair[k % 2]).unwrap();
        // Quiet: this render's thread has finished its work (published, digested), then the level.
        let t = std::time::Instant::now();
        while cache.stats().finished < k as u64 + 1 {
            assert!(t.elapsed() < Duration::from_secs(30), "{:?}", cache.stats());
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut low = u64::MAX;
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(10));
            // As in `settled_bytes`: the engine's rayon threads live through the whole series, and each
            // conversion leaves deferred garbage in crossbeam-epoch that is freed only by a later collect.
            collect_epoch_garbage();
            low = low.min(dhat::HeapStats::get().curr_bytes as u64);
        }
        heap.push(low);
        // The message of the thread check needs the names of the baseline and of the samples whose count moved
        // away from it. The baseline is taken at WARMUP - 2, before the flat window (from WARMUP - 1): a String
        // pushed later would be live in every later sample but not in the one it was pushed at. Any other sample
        // keeps an empty String (no allocation) unless its count differs from the baseline sample WARMUP.
        // `finished` advances while the render thread is still on its way out (it publishes, then returns), and
        // on a loaded host the exit can come tens of ms later: a count read in between sees one thread more
        // that is gone a moment after (candidate-gate run 990). So, from the baseline on, a count above the
        // baseline is read again for up to SETTLE; a thread that is held (accumulation) never goes away, so the
        // check still fails with the count and the names of the sample.
        // The baseline sample itself is settled too: a count caught with an exiting thread still in it, as the
        // baseline, makes every later (lower) sample "differ", and each of those pushes a thread-name String
        // that moves the live heap by its length (the +66 byte steps of runs 15165, 16771 and 19046).
        let count = threads_settled(if k > WARMUP {
            Some(threads[WARMUP])
        } else if k == WARMUP {
            None
        } else {
            Some(u64::MAX)
        });
        threads.push(count);
        names.push(if k == WARMUP - 2 || (k > WARMUP && count != threads[WARMUP]) {
            thread_names()
        } else {
            String::new()
        });
        mapped.push(proc_status("VmSize:"));
        max_held = max_held.max(cache.stats().threads_held);
        if let Some(left) = next.checked_duration_since(std::time::Instant::now()) {
            std::thread::sleep(left);
        }
    }
    let s = cache.stats();
    assert_eq!(s.started, n as u64, "every read was a render: {s:?}");
    tree.close_upsample();
    (heap, threads, mapped, max_held, names)
}

/// The series of the standard (test 1) in one open cache: 100 conversions, the level after each EQUAL after the
/// second, the thread count and the number of mapped thread stacks equal; and the control, which leaks 4 KiB per
/// conversion, must fail it.
fn series_in_one_cache(root: &std::path::Path, images: &[(String, std::path::PathBuf)]) {
    const N: usize = 100;
    let (_, img) = images.iter().find(|(id, _)| id == GOOD).unwrap();
    let (heap, threads, mapped, held, names) = conversions_in_one_cache(root, img, false, N);
    eprintln!(
        "one open cache, {N} conversions: heap at 1, {WARMUP}, {N}: {} {} {}; threads {:?}..{:?}; mapped kB (observation) {:?}..{:?}",
        heap[0],
        heap[WARMUP - 1],
        heap[N - 1],
        threads.iter().min().unwrap(),
        threads.iter().max().unwrap(),
        mapped.iter().min().unwrap(),
        mapped.iter().max().unwrap()
    );
    let (leaky, _, leaky_mapped, _, _) = conversions_in_one_cache(root, img, true, N);
    // The control: 4 KiB per conversion leaked, exactly, and the check sees it.
    assert!(
        !flat(&leaky[WARMUP - 1..]),
        "the series control did not fail: the check cannot see 4 KiB per conversion"
    );
    // At least 4 KiB per conversion (the kept thread's handle is a little heap too).
    assert!(
        leaky[N - 1] - leaky[WARMUP] >= 4096 * (N - 1 - WARMUP) as u64,
        "the control does not leak what it should: {leaky:?}"
    );
    // The real series: exactly flat from the warm-up on, the thread count and the mapped stacks equal.
    // Exact in the `tests` job and the candidate gate. Under cargo-llvm-cov (instrumented, slower, often on a
    // loaded runner) the one-time steps (the capacity of `Traffic::heads` doubling, a spare thread's name
    // String at a sample) can arrive after WARMUP: there the series must stay inside a bounded band, far
    // below what a leak of 4 KiB per conversion adds (the control above still has to fail the exact check).
    if std::env::var_os("CARGO_LLVM_COV").is_some() {
        let tail = &heap[WARMUP - 1..];
        let spread = tail.iter().max().unwrap() - tail.iter().min().unwrap();
        assert!(
            spread <= COVERAGE_BAND,
            "under coverage the heap ranges {spread} bytes across {N} conversions (allowed {COVERAGE_BAND}): {heap:?}"
        );
    } else {
        assert!(
            flat(&heap[WARMUP - 1..]),
            "the heap is not exactly flat across {N} conversions in one cache (from conversion {WARMUP}): {heap:?}"
        );
    }
    assert!(
        threads[WARMUP..].iter().all(|&t| t == threads[WARMUP]),
        "render threads accumulate in one open cache: {threads:?}; thread names at the samples that differ from sample {WARMUP}: {:?}; baseline names (sample {}): {}",
        (WARMUP..N).filter(|&k| threads[k] != threads[WARMUP]).map(|k| (k, &names[k])).collect::<Vec<_>>(),
        WARMUP - 2,
        names[WARMUP - 2]
    );
    // The cache's own count of render threads it holds (running ones and finished ones not yet joined).
    assert!(held <= 2, "the cache holds {held} render threads after {N} conversions: they are not joined");
    // The mapped size (the kept-stack leak is far above its noise): the range over the measured part.
    let range = |v: &[u64]| v[WARMUP..].iter().max().unwrap() - v[WARMUP..].iter().min().unwrap();
    assert!(
        range(&mapped) <= MAPPED_SLACK_KB,
        "the mapped size ranges {} kB over the conversions {WARMUP} to {N} (allowed {MAPPED_SLACK_KB}): {mapped:?}",
        range(&mapped)
    );
    // And the control: a finished thread kept per conversion moves it far beyond the margin.
    assert!(
        leaky_mapped[N - 1] > leaky_mapped[WARMUP] + MAPPED_SLACK_KB,
        "the mapped-size check cannot see a finished thread kept per conversion: {leaky_mapped:?}"
    );
}

#[test]
fn the_view_does_not_grow_the_heap_and_the_check_can_fail() {
    // As the binary does it, before any thread allocates (#73): one malloc arena. Without it, a thread that
    // allocates for the first time in a later cycle can take a new arena, a one-time 64 MiB step of the
    // mapped size (address space, not memory) that has nothing to do with the view. (The mapped size is
    // an observation only: malloc's mappings move it by several MB.)
    sacdfs::engine::limit_malloc_arenas();
    let _profiler = dhat::Profiler::builder().testing().build();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut images = vec![(GOOD.to_owned(), image(&cases().into_iter().find(|c| c["id"] == GOOD).unwrap()))];
    for id in HOSTILE {
        if let Some(c) = cases().into_iter().find(|c| c["id"] == id) {
            images.push((id.to_owned(), image(&c)));
        }
    }
    assert!(images.len() >= 3, "{} images", images.len());

    // The real series.
    // The series are made at their full size first: a `Vec` that grows while it is being filled
    // (4, 8, 16 elements) is allocation the referee counts as the program's. That was the whole of the
    // +32 and +64 byte steps the first calibration saw (see the bisection in the memory-gate evidence).
    let (mut clean, mut threads, mut mapped) =
        (Vec::with_capacity(CYCLES), Vec::with_capacity(CYCLES), Vec::with_capacity(CYCLES));
    for _ in 0..CYCLES {
        cycle(root, &images, false);
        clean.push(settled_bytes());
        // Settled against the second cycle's count (the baseline the check below uses): an exiting thread of the
        // cycle that is still in `/proc` on a loaded host is not a kept one (candidate-gate run 20471).
        threads.push(threads_settled(if threads.len() >= 2 { Some(threads[1]) } else { Some(u64::MAX) }));
        mapped.push(proc_status("VmSize:"));
    }
    eprintln!("threads after each cycle: {threads:?}; mapped size kB (an observation): {mapped:?}");
    let peak = dhat::HeapStats::get().max_bytes as u64;
    eprintln!("live heap after each cycle (bytes), clean: {clean:?}; peak {peak}");
    // The control: the same cycle with a leak of 4 KiB and a thread each time.
    let (mut leaky, mut leaky_threads, mut leaky_mapped) =
        (Vec::with_capacity(CYCLES), Vec::with_capacity(CYCLES), Vec::with_capacity(CYCLES));
    for _ in 0..CYCLES {
        cycle(root, &images, true);
        leaky.push(settled_bytes());
        leaky_threads.push(proc_status("Threads:"));
        leaky_mapped.push(proc_status("VmSize:"));
    }
    eprintln!("live heap after each cycle (bytes), leaking 4 KiB per cycle: {leaky:?}");
    assert!(
        leaky_threads[CYCLES - 1] > leaky_threads[1],
        "the thread check cannot see a kept thread: {leaky_threads:?}"
    );
    assert!(!flat(&leaky), "the positive control did not fail: the check cannot see a leak ({leaky:?})");
    // Smaller leaks, far below the 2304-byte block of the old dip: the exact check still sees each of them. (A check
    // that let 2304 bytes per cycle through would not.)
    for bytes in [64usize, 1024] {
        SMALL_LEAK.store(bytes, std::sync::atomic::Ordering::SeqCst);
        let mut small = Vec::with_capacity(CYCLES);
        for _ in 0..CYCLES {
            cycle(root, &images, false);
            small.push(settled_bytes());
        }
        SMALL_LEAK.store(0, std::sync::atomic::Ordering::SeqCst);
        eprintln!("live heap after each cycle (bytes), leaking {bytes} bytes per cycle: {small:?}");
        assert!(!flat(&small), "the positive control of {bytes} bytes per cycle did not fail ({small:?})");
        assert!(
            small[CYCLES - 1].saturating_sub(small[1]) >= bytes as u64 * (CYCLES as u64 - 2),
            "the control of {bytes} bytes per cycle does not leak what it should: {small:?}"
        );
    }
    assert!(
        flat(&clean),
        "the heap is not exactly flat across cycles of the upsampled view: {} bytes after cycle 2, {} after cycle \
         {CYCLES}; per cycle: {clean:?}",
        clean[1],
        clean[CYCLES - 1]
    );
    // And N conversions inside ONE open cache (a cache closed after each cycle joins every thread, so the
    // cycles above cannot see a thread or a buffer kept per render for the life of the daemon).
    series_in_one_cache(root, &images);
    // Every render thread of a cycle was joined: no more threads at the end than after the warm-up, and
    // the number of mapped thread stacks (a finished thread nobody joined keeps its stack) equal.
    assert!(
        threads[CYCLES - 1] <= threads[1],
        "render threads are kept: {} after cycle 2, {} after cycle {CYCLES} ({threads:?})",
        threads[1],
        threads[CYCLES - 1]
    );
    assert!(
        peak <= PEAK_BYTES,
        "the heap peaked at {peak} bytes during the clean cycles (allowed {PEAK_BYTES})"
    );
}
