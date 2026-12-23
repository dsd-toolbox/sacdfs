// SPDX-License-Identifier: GPL-3.0-or-later

//! Another disc put in place of an image under a live mount (#1037), in every way a user does
//! it: renamed over it, copied over it in place, removed and added again, with a file open,
//! while sacdfs is stopped; with and without the persistent seek index and `--flatten`, and
//! with a single image as SOURCE. Each time the new disc must appear by
//! itself: its names, sizes, times and bytes, also at a path a client asks for without listing
//! the folder first.
//!
//! Needs `/dev/fuse` and `fusermount3`; skips without them like the other mount tests.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, SystemTime};

use common::*;
use sacdfs::disc::Tuning;
use sacdfs::engine::Engine;
use sacdfs::sidecar::Sidecars;
use sacdfs::track::Reader;
use sacdfs::tree::{Output, SourceDir, Tree};

/// The disc listed first; one of the same length; one of another length.
const IMAGE: &str = "images/no-igl.iso";
const SAME_SIZE: &str = "images/no-text.iso";
const OTHER_SIZE: &str = "images/dsd-stereo-mch-2048.iso";

/// The files a disc's folder shows, by path below it: their size and hash (short in a message).
type Shown = BTreeMap<PathBuf, (u64, String)>;

fn file(bytes: &[u8]) -> (u64, String) {
    (bytes.len() as u64, sha256(bytes))
}

struct Mount {
    child: Option<Child>,
    dir: tempfile::TempDir,
}

impl Mount {
    /// Mounts `source` with the options `extra`, the seek index in `cache` or off.
    fn start(source: &Path, cache: Option<&Path>, extra: &[&str]) -> Mount {
        let dir = tempfile::tempdir().unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sacdfs"));
        cmd.args(["-f", "--threads", "2", "--format", "dsf", "--index-cache"]);
        match cache {
            Some(c) => cmd.arg(c),
            None => cmd.arg("off"),
        };
        let child = cmd.args(extra).arg(source).arg(dir.path()).spawn().unwrap();
        let m = Mount { child: Some(child), dir };
        let p = m.path();
        wait_for("the mount", || is_mounted(&p));
        m
    }

    fn path(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap()
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        let p = self.path();
        if is_mounted(&p) {
            let _ = Command::new("fusermount3").arg("-u").arg("-z").arg(&p).status();
        }
        if let Some(mut c) = self.child.take() {
            common::stop_gracefully(&mut c);
        }
    }
}

fn image(name: &str) -> Vec<u8> {
    std::fs::read(corpus().join(name)).unwrap()
}

/// What the folder of a disc whose image is `name` must show, in a library laid out as the
/// tests' (a disc without text gets some from its file's name).
fn expected(name: &str) -> Shown {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("disc.iso");
    std::fs::write(&path, image(name)).unwrap();
    let tree = Tree::with_options(SourceDir::scan(&path).unwrap(), Tuning::default(), Output::dsf_only())
        .watching(&Sidecars::none());
    let engine = Engine::new(1, 8 << 20).unwrap();
    tree.all_files()
        .into_iter()
        .map(|(p, f)| {
            // Below the image's own folder.
            let below: PathBuf = p.components().skip(1).collect();
            (below, file(&Reader::new(f.clone()).read(&engine, 0, f.size).unwrap().0))
        })
        .collect()
}

/// Every file below `dir` as a scanner finds it: listed, its size taken, read whole. `None`
/// while anything of it fails.
fn scan(dir: &Path) -> Option<Shown> {
    let mut out = Shown::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()? {
            let p = e.ok()?.path();
            let meta = std::fs::metadata(&p).ok()?;
            if meta.is_dir() {
                stack.push(p);
                continue;
            }
            let bytes = std::fs::read(&p).ok()?;
            if bytes.len() as u64 != meta.len() {
                return None;
            }
            out.insert(p.strip_prefix(dir).ok()?.to_owned(), file(&bytes));
        }
    }
    Some(out)
}

/// Whether the files `want` are at their paths below `dir`, and those only `old` had are not,
/// asked for by path: nothing is listed.
fn at_paths(dir: &Path, want: &Shown, old: &Shown) -> bool {
    want.iter().all(|(p, new)| {
        let p = dir.join(p);
        std::fs::metadata(&p).is_ok_and(|m| m.len() == new.0)
            && std::fs::read(&p).is_ok_and(|b| file(&b) == *new)
    }) && old.keys().filter(|p| !want.contains_key(*p)).all(|p| std::fs::metadata(dir.join(p)).is_err())
}

/// Puts `content` at `path` by a rename.
fn rename_over(path: &Path, content: &[u8]) {
    let tmp = path.with_file_name(".new.part");
    std::fs::write(&tmp, content).unwrap();
    std::fs::rename(&tmp, path).unwrap();
}

/// Writes `content` over the file at `path`, the same inode, as `cp` does. With `keep_time` its
/// modification time is put back.
fn overwrite(path: &Path, content: &[u8], keep_time: bool) {
    let was = std::fs::metadata(path).unwrap().modified().unwrap();
    let f = std::fs::File::options().write(true).truncate(!keep_time).open(path).unwrap();
    write_all_at(&f, content, 0).unwrap();
    if keep_time {
        f.set_modified(was).unwrap();
    }
}

/// The ways an image is replaced: its folder's name, the new disc, and the change.
type Case = (&'static str, &'static str, fn(&Path, &[u8]));

const CASES: &[Case] = &[
    ("renamed", OTHER_SIZE, rename_over),
    ("renamed same size", SAME_SIZE, rename_over),
    ("in place", OTHER_SIZE, |p, c| overwrite(p, c, false)),
    ("in place same size", SAME_SIZE, |p, c| overwrite(p, c, false)),
    ("in place same size and time", SAME_SIZE, |p, c| overwrite(p, c, true)),
    ("removed and added", OTHER_SIZE, |p, c| {
        std::fs::remove_file(p).unwrap();
        std::thread::sleep(Duration::from_secs(3));
        std::fs::write(p, c).unwrap();
    }),
];

/// A library with [`IMAGE`] in a folder per case, dated an hour ago.
fn library() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().canonicalize().unwrap();
    let hour_ago = SystemTime::now() - Duration::from_secs(3600);
    for (name, ..) in CASES {
        let album = lib.join("artist").join(name);
        std::fs::create_dir_all(&album).unwrap();
        std::fs::write(album.join("disc.iso"), image(IMAGE)).unwrap();
        let f = std::fs::File::options().write(true).open(album.join("disc.iso")).unwrap();
        f.set_modified(hour_ago).unwrap();
    }
    (dir, lib)
}

/// Runs every case under one mount, and returns what failed. With `listing`, the client lists
/// the folder after the change; without, it asks for the files by path only.
fn run_cases(flatten: bool, index: bool, listing: bool) -> Vec<String> {
    let old = expected(IMAGE);
    let (_dir, lib) = library();
    let cache = tempfile::tempdir().unwrap();
    let extra: &[&str] = if flatten { &["--flatten"] } else { &[] };
    let m = Mount::start(&lib, index.then_some(cache.path()), extra);
    let shown = |name: &str| {
        let album = m.path().join("artist").join(name);
        if flatten { album } else { album.join("disc") }
    };
    // Listed and read, by every case at once, so that the waits below are shared.
    let mut open = Vec::new();
    for (name, ..) in CASES {
        assert_eq!(scan(&shown(name)).as_ref(), Some(&old), "{name}: before the change");
        let first = shown(name).join(old.keys().next().unwrap());
        open.push((std::fs::File::open(&first).unwrap(), std::fs::read(&first).unwrap()));
    }
    settle_mtime();
    for (name, new, change) in CASES {
        change(&lib.join("artist").join(name).join("disc.iso"), &image(new));
    }
    // "Within a short time": the refresh interval is 2 s.
    let mut left: Vec<&Case> = CASES.iter().collect();
    let start = std::time::Instant::now();
    while !left.is_empty() && start.elapsed() < Duration::from_secs(12) * time_scale() {
        std::thread::sleep(Duration::from_millis(500));
        left.retain(|(name, new, _)| {
            let (dir, new) = (shown(name), expected(new));
            !if listing { scan(&dir).as_ref() == Some(&new) } else { at_paths(&dir, &new, &old) }
        });
    }
    // A file open since before never gives bytes of the new disc.
    let mut failed: Vec<String> =
        left.iter().map(|(n, ..)| format!("{n}: the new disc is not there")).collect();
    for ((name, ..), (f, first)) in CASES.iter().zip(&open) {
        let mut buf = vec![0; first.len()];
        if let Ok(n) = f.read_at(&mut buf, 0) {
            if buf[..n] != first[..n] {
                failed.push(format!("{name}: an open file gives other bytes"));
            }
        }
    }
    failed.iter().map(|f| format!("flatten {flatten}, index {index}, listing {listing}: {f}")).collect()
}

#[test]
fn a_replaced_disc_appears_by_itself() {
    skip_without_fuse!();
    let mut failed = Vec::new();
    for (flatten, index) in [(false, false), (false, true), (true, false), (true, true)] {
        failed.extend(run_cases(flatten, index, true));
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn a_replaced_disc_is_found_by_path() {
    skip_without_fuse!();
    let mut failed = Vec::new();
    for flatten in [false, true] {
        failed.extend(run_cases(flatten, true, false));
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The old disc's names go with it, also for a client that asks for nothing else and when the
/// new disc has fewer tracks: the kernel keeps a track file's name for a day.
#[test]
fn the_names_of_a_replaced_disc_go() {
    skip_without_fuse!();
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().canonicalize().unwrap();
    std::fs::create_dir(lib.join("album")).unwrap();
    let path = lib.join("album/disc.iso");
    std::fs::write(&path, image(OTHER_SIZE)).unwrap();
    let m = Mount::start(&lib, None, &[]);
    let shown = m.path().join("album/disc");
    let (old, new) = (expected(OTHER_SIZE), expected(SAME_SIZE));
    assert!(old.len() > new.len() && old.keys().all(|p| !new.contains_key(p)));
    assert_eq!(scan(&shown).as_ref(), Some(&old));
    settle_mtime();
    rename_over(&path, &image(SAME_SIZE));
    wait_for("the old names to go", || old.keys().all(|p| std::fs::metadata(shown.join(p)).is_err()));
    assert_eq!(scan(&shown), Some(new));
}

/// Replaced while sacdfs is stopped, then mounted with the seek index of the disc before.
#[test]
fn a_disc_replaced_while_stopped_is_not_read_through_the_old_index() {
    skip_without_fuse!();
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().canonicalize().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::create_dir(lib.join("album")).unwrap();
    let path = lib.join("album/disc.iso");
    std::fs::write(&path, image(IMAGE)).unwrap();
    for name in [IMAGE, SAME_SIZE, OTHER_SIZE] {
        overwrite(&path, &image(name), name == SAME_SIZE);
        let m = Mount::start(&lib, Some(cache.path()), &[]);
        assert_eq!(scan(&m.path().join("album/disc")), Some(expected(name)), "{name}");
    }
}

/// A single image as SOURCE, in every way it is replaced, for a client that asks only for the
/// attributes of the mount's root, as an NFS server does for clients that keep names and
/// listings until a folder's time moves (#1045): that time moves, and the new disc is there.
#[test]
fn a_replaced_single_image_moves_the_roots_time() {
    skip_without_fuse!();
    let old = expected(IMAGE);
    for (name, new, change) in CASES {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("disc.iso");
        std::fs::write(&path, image(IMAGE)).unwrap();
        let m = Mount::start(&path, None, &[]);
        let shown = m.path().join("disc");
        assert_eq!(scan(&shown).as_ref(), Some(&old), "{name}: before the change");
        let time = || std::fs::metadata(m.path()).unwrap().modified().unwrap();
        let before = time();
        settle_mtime();
        assert_eq!(time(), before, "{name}: nothing changed yet");
        change(&path, &image(new));
        wait_for(&format!("{name}: the root's new time"), || time() > before);
        let new = expected(new);
        wait_for(&format!("{name}: the new disc"), || at_paths(&shown, &new, &old));
    }
}

/// The same for a client that opens and reads the files.
#[test]
fn a_replaced_single_image_appears_by_itself() {
    skip_without_fuse!();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("disc.iso");
    std::fs::write(&path, image(IMAGE)).unwrap();
    let m = Mount::start(&path, None, &[]);
    let shown = m.path().join("disc");
    assert_eq!(scan(&shown), Some(expected(IMAGE)));
    settle_mtime();
    rename_over(&path, &image(OTHER_SIZE));
    let new = expected(OTHER_SIZE);
    wait_for("the new disc", || scan(&shown).as_ref() == Some(&new));
}

/// An image caught half copied (its master TOC there, its area TOC not yet) is left out, and
/// shown once the copy is done, though its folder's time does not move again.
#[test]
fn an_image_listed_half_copied_is_shown_when_whole() {
    skip_without_fuse!();
    for flatten in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(lib.join("artist/album")).unwrap();
        let path = lib.join("artist/album/disc.iso");
        std::fs::write(&path, image(IMAGE)).unwrap();
        let m = Mount::start(&lib, None, if flatten { &["--flatten"] } else { &[] });
        let album = m.path().join("artist/album");
        let shown = if flatten { album } else { album.join("disc") };
        assert_eq!(scan(&shown), Some(expected(IMAGE)), "flatten {flatten}");
        settle_mtime();
        let whole = image(OTHER_SIZE);
        // Up to the master TOC's first sector.
        overwrite(&path, &whole[..511 * 2048], false);
        wait_for("the disc left out", || scan(&shown).is_none_or(|s| s.is_empty()));
        settle_mtime();
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        write_all_at(&f, &whole[511 * 2048..], 511 * 2048).unwrap();
        drop(f);
        let new = expected(OTHER_SIZE);
        wait_for("the whole disc", || scan(&shown).as_ref() == Some(&new));
    }
}
