// SPDX-License-Identifier: GPL-3.0-or-later

//! No heap growth inside one mount while the library changes (#1127): albums are added under
//! a new name each time, listed, read and removed, thousands of times, on one [`Tree`], with
//! dhat-rs counting the live heap. `no_growth.rs` unmounts between cycles and so frees
//! whatever a tree keeps per name; a soak of hours sees whole MiB only. This one counts bytes
//! per added-and-removed album: a table that keeps an entry per name shows within seconds.
//!
//! The tags cache is part of it: a tags directory with a file for the image is installed, so
//! that each added album fills what it caches. One test in the file: dhat allows one profiler
//! per process. Needs no FUSE.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::Duration;

use sacdfs::disc::{Disc, Tuning};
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
const PER_ALBUM_BYTES: i64 = 16;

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

fn round(tree: &Tree, lib: &Path, tags_file: &Path, r: usize) {
    // The tags file is edited every round (#121), as the soak does: the reload must not keep the old text.
    fs::write(tags_file, format!("[track.1]\ntitle = \"Soak edit {r}, {}\"\n", "x".repeat(r))).unwrap();
    let image = common::corpus().join("images").join(format!("{IMAGE}.iso"));
    let names: Vec<OsString> = (0..ALBUMS).map(|i| format!("album-{r}-{i}.iso").into()).collect();
    for n in &names {
        std::os::unix::fs::symlink(&image, lib.join(n)).unwrap();
    }
    tree.sweep();
    walk(tree, ROOT);
    for n in &names {
        fs::remove_file(lib.join(n)).unwrap();
    }
    tree.sweep();
    walk(tree, ROOT);
}

#[test]
fn no_heap_growth_while_albums_come_and_go() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    fs::create_dir_all(&lib).unwrap();
    let keep = common::corpus().join("images").join(format!("{IMAGE}.iso"));
    std::os::unix::fs::symlink(&keep, lib.join("keep.iso")).unwrap();
    // A tags file for the image, as in the soak: what a tags directory caches for each album
    // path (the cache kept one entry for every path that ever was, #1127).
    let tags = dir.path().join("tags");
    fs::create_dir_all(&tags).unwrap();
    sacdfs::tags::install(Some(sacdfs::tags::Store::new(&tags)));
    let key = sacdfs::tags::disc_key(Disc::open(&keep, 0, Tuning::default()).unwrap().toc());
    let tags_file = tags.join(format!("{key}.toml"));
    fs::write(&tags_file, "[track.1]\ntitle = \"Soak\"\n").unwrap();
    let root = SourceDir::scan_with(&lib, &Sidecars::standard(), None).unwrap();
    let tree = Tree::with_options(root, Tuning::default(), Output::dsf_only())
        .watching(&Sidecars::standard())
        .with_refresh(Duration::ZERO)
        // What is kept for an image that went is dropped at once here: a day would hide the bound.
        .with_layout_memory(Duration::ZERO);
    let mut after = Vec::new();
    for r in 0..ROUNDS {
        round(&tree, &lib, &tags_file, r);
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
