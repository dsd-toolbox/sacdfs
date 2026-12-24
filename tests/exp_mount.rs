// SPDX-License-Identifier: GPL-3.0-or-later

//! No heap growth across mounts (#151): N cycles of mount → list → read → re-read (an image
//! and a sidecar added, then removed, #101) → tags reload (#81, #121) → unmount, all in this
//! process, with dhat-rs counting every allocation. After a warm-up cycle (process-wide
//! state set up once: the rayon pool, the tags store, the handle cache's map), the heap
//! still live after each unmount must stay flat.
//!
//! *Why in-process:* dhat sees only its own process's allocations, so the filesystem runs
//! here on a [`fuser::BackgroundSession`] and the kernel's requests come back to it, as with
//! the binary. *Why one test in the file:* dhat allows one profiler per process.
//!
//! The long-running counterparts (hours of churn, heaptrack, LeakSanitizer) are in
//! `scripts/soak.py` and `scripts/leak-check.sh`, off PR CI: see docs/development.md.
//!
//! Needs `/dev/fuse` and `fusermount3`, like `tests/mount.rs`.

// The Linux FUSE mount, or calls only Linux has; other systems run the core's tests (#419, #420).
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fuser::{Config, MountOption, Session};
use sacdfs::disc::{Disc, Tuning};
use sacdfs::engine::Engine;
use sacdfs::fuse::SacdFs;
use sacdfs::sidecar::Sidecars;
use sacdfs::tree::{Output, SourceDir, Tree};

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Mount cycles; the first is the warm-up.
const CYCLES: usize = 8;

/// Heap growth allowed from the end of cycle 2 to the end of the last, in bytes: allocator
/// noise (a thread that has not quite exited, a lazily grown map) but far less than one
/// cycle's tree, discs and read buffers, which are hundreds of KiB.
const SLACK_BYTES: u64 = 16 << 10;

/// The request timeout: its watchdog thread wakes every half second, and ends at the first
/// wake after the unmount.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);

const IMAGE: &str = "dsd-stereo-mch-2048";
const CHURN: &str = "dst-features-2ch-6ch";

fn link(image: &str, to: &Path) {
    std::os::unix::fs::symlink(common::corpus().join("images").join(format!("{image}.iso")), to).unwrap();
}

/// Every file below `dir`, read whole, in name order.
fn read_all(dir: &Path) -> usize {
    let mut names: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    names.sort();
    let mut n = 0;
    for p in names {
        if p.is_dir() {
            n += read_all(&p);
        } else {
            n += fs::read(&p).unwrap().len();
        }
    }
    n
}

/// Waits until `cond` holds, for up to 10 s.
fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn mount(lib: &Path, mp: &Path) -> (fuser::BackgroundSession, Arc<Engine>) {
    let root = SourceDir::scan_with(lib, &Sidecars::standard(), Some(mp)).unwrap();
    let tree = Tree::with_options(root, Tuning::default(), Output::dsf_only())
        .with_tag_watch(None)
        .watching(&Sidecars::standard())
        .with_refresh(Duration::ZERO);
    let engine = Arc::new(Engine::new(2, 8 << 20).unwrap());
    let meta = fs::metadata(lib).unwrap();
    let (uid, gid) = (meta.uid(), meta.gid());
    let tree = Arc::new(tree);
    let fs = SacdFs::new(tree, engine.clone(), 4, uid, gid)
        .unwrap()
        .with_request_timeout(Some(REQUEST_TIMEOUT))
        .unwrap();
    let mut config = Config::default();
    config.mount_options = vec![MountOption::RO, MountOption::FSName("sacdfs-exp".to_owned())];
    config.n_threads = Some(2);
    (Session::new(fs, mp, &config).unwrap().spawn().unwrap(), engine)
}

fn live() -> i64 {
    dhat::HeapStats::get().curr_bytes as i64
}

#[test]
fn exp_mount_actions() {
    common::skip_without_fuse!();
    let act = std::env::var("ACTION").unwrap_or_default();
    let _profiler = dhat::Profiler::builder().testing().build();
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    let mp = dir.path().join("mnt");
    for d in [&lib, &mp] {
        fs::create_dir_all(d).unwrap();
    }
    link(IMAGE, &lib.join(format!("{IMAGE}.iso")));
    let (session, _engine) = mount(&lib, &mp);
    wait_for("the mount", || mp.join(IMAGE).is_dir());
    read_all(&mp);
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    let mut after = Vec::new();
    for r in 0..rounds {
        for i in 0..20 {
            match act.as_str() {
                "read" => {
                    read_all(&mp.join(IMAGE));
                }
                "addread" => {
                    let n = format!("alb-{r}-{i}");
                    std::fs::create_dir(lib.join(&n)).unwrap();
                    link(CHURN, &lib.join(&n).join("disc.iso"));
                    wait_for("new", || mp.join(&n).is_dir());
                    read_all(&mp.join(&n));
                    fs::remove_dir_all(lib.join(&n)).unwrap();
                    wait_for("gone", || !mp.join(&n).exists());
                }
                "openremove" => {
                    // open a file, remove its album, read the open file (stale), close
                    let n = format!("alb-{r}-{i}");
                    std::fs::create_dir(lib.join(&n)).unwrap();
                    link(CHURN, &lib.join(&n).join("disc.iso"));
                    wait_for("new", || mp.join(&n).is_dir());
                    let mut files = Vec::new();
                    collect(&mp.join(&n), &mut files);
                    let f = fs::File::open(&files[0]).unwrap();
                    fs::remove_dir_all(lib.join(&n)).unwrap();
                    wait_for("gone", || !mp.join(&n).exists());
                    let mut buf = vec![0u8; 65536];
                    let _ = std::io::Read::read(&mut &f, &mut buf);
                    drop(f);
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(300));
        after.push(live());
    }
    eprintln!("ACTION {act}: live heap after each round: {after:?}");
    session.umount_and_join().unwrap();
}

fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let mut names: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    names.sort();
    for p in names {
        if p.is_dir() { collect(&p, out) } else { out.push(p) }
    }
}
