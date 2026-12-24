// SPDX-License-Identifier: GPL-3.0-or-later

//! No heap growth inside one mount while the library changes (#1127): albums are added under
//! a new name each time, listed, read and removed, thousands of times, on one [`Tree`], with
//! dhat-rs counting the live heap. `no_growth.rs` unmounts between cycles and so frees
//! whatever a tree keeps per name; a soak of hours sees whole MiB only. This one counts bytes
//! per added-and-removed album: a table that keeps an entry per name shows within seconds.
//!
//! One test in the file: dhat allows one profiler per process. Needs no FUSE.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::Duration;

use sacdfs::disc::Tuning;
use sacdfs::sidecar::Sidecars;
use sacdfs::tree::{Output, ROOT, SourceDir, Tree};

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

const IMAGE: &str = "dsd-stereo-mch-2048";
/// Albums added and removed in one round, each under a name not used before.
const ALBUMS: usize = 200;
/// Rounds; the first four are the warm-up.
const ROUNDS: usize = 40;
/// Live bytes kept per album added and removed, at most. A name kept as a path and a
/// table entry is over 100 bytes; what a fixed cost leaves is far under this.
const PER_ALBUM_BYTES: i64 = 0;

fn live() -> i64 {
    dhat::HeapStats::get().curr_bytes as i64
}

/// Lists everything the tree shows below `ino`.
fn walk(tree: &Tree, ino: u64) {
    let Some(entries) = tree.children(ino) else { return };
    for e in entries.iter() {
        walk(tree, e.ino);
    }
}

fn round(tree: &Tree, lib: &Path, r: usize) {
    let act = std::env::var("ACTION").unwrap_or_default();
    let names: Vec<OsString> = (0..ALBUMS).map(|i| format!("cover-{r}-{i}.jpg").into()).collect();
    match act.as_str() {
        "covers" => {
            for n in &names {
                fs::write(lib.join(n), b"\xff\xd8\xff\xe0 soak soak").unwrap();
            }
            tree.sweep();
            walk(tree, ROOT);
            for n in &names {
                fs::remove_file(lib.join(n)).unwrap();
            }
            tree.sweep();
            walk(tree, ROOT);
        }
        "art" => {
            for i in 0..ALBUMS {
                let art = lib.join("Artwork");
                fs::create_dir_all(&art).unwrap();
                fs::write(art.join("back.png"), format!("png {r} {i}")).unwrap();
                tree.sweep();
                walk(tree, ROOT);
                fs::remove_dir_all(&art).unwrap();
                tree.sweep();
                walk(tree, ROOT);
            }
        }
        "replace" => {
            // the same name, a different image each time (an image replaced in place)
            let imgs = ["dsd-stereo-mch-2048", "dst-features-2ch-6ch", "album-set-disc-2-of-3"];
            for i in 0..ALBUMS {
                let p = lib.join("swap.iso");
                let _ = fs::remove_file(&p);
                std::os::unix::fs::symlink(
                    common::corpus().join("images").join(format!("{}.iso", imgs[(r + i) % 3])),
                    &p,
                )
                .unwrap();
                tree.sweep();
                walk(tree, ROOT);
            }
        }
        _ => {}
    }
}

#[test]
fn exp_actions() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    fs::create_dir_all(&lib).unwrap();
    let keep = common::corpus().join("images").join(format!("{IMAGE}.iso"));
    std::os::unix::fs::symlink(&keep, lib.join("keep.iso")).unwrap();
    let root = SourceDir::scan_with(&lib, &Sidecars::standard(), None).unwrap();
    let tree = Tree::with_options(root, Tuning::default(), Output::dsf_only())
        .watching(&Sidecars::standard())
        .with_refresh(Duration::ZERO);
    let mut after = Vec::new();
    for r in 0..ROUNDS {
        round(&tree, &lib, r);
        after.push(live());
    }
    eprintln!("live heap after each round (bytes): {after:?}");
    let grown = after[ROUNDS - 1] - after[3];
    let per_album = grown / (ALBUMS * (ROUNDS - 4)) as i64;
    assert!(
        per_album <= PER_ALBUM_BYTES,
        "the heap grows while albums come and go: {per_album} bytes per album added and removed \
         ({grown} bytes over {} albums); per round: {after:?}",
        ALBUMS * (ROUNDS - 4)
    );
}
