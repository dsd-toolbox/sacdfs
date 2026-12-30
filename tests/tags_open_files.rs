// SPDX-License-Identifier: GPL-3.0-or-later

//! A track file that is open while its tags change (#1115). The file keeps its number, so the kernel
//! keeps one set of pages and one size for the readers of both states: a new open must give the whole
//! new file all the same, and a handle from before the change its old bytes.
//!
//! The mount test needs `/dev/fuse` and `fusermount3`, like `tests/mount.rs`.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ffi::OsStr;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use common::*;
use sacdfs::disc::Tuning;
use sacdfs::engine::Engine;
use sacdfs::sidecar::Sidecars;
use sacdfs::sidecar_tags;
use sacdfs::tree::{Output, ROOT, SourceDir, Tree};
use sacdfs::vfs::{Caching, Lookup, Opened, Volume};

const IMAGE: &str = "dsd-stereo-mch-2048";

struct Mount {
    child: Option<Child>,
    at: PathBuf,
    _dirs: [tempfile::TempDir; 2],
}

impl Mount {
    fn new(source: &Path, tags: &Path) -> Mount {
        let (at, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let child = Command::new(env!("CARGO_BIN_EXE_sacdfs"))
            .env("XDG_CACHE_HOME", cache.path())
            .args(["-f", "--index-cache", "off", "--tags"])
            .arg(tags)
            .arg(source)
            .arg(at.path())
            .spawn()
            .unwrap();
        let m = Mount { child: Some(child), at: at.path().canonicalize().unwrap(), _dirs: [at, cache] };
        wait_for("the mount", || is_mounted(&m.at));
        m
    }

    /// The first stereo track's file with the extension `ext`.
    fn track(&self, ext: &str) -> PathBuf {
        let dir = self.at.join("disc/Stereo");
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension() == Some(OsStr::new(ext)))
            .collect();
        v.sort();
        v.swap_remove(0)
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        if is_mounted(&self.at) {
            let _ = Command::new("fusermount3").arg("-u").arg("-z").arg(&self.at).status();
        }
        if let Some(mut c) = self.child.take() {
            stop_gracefully(&mut c);
        }
    }
}

/// What `f` gives from its start to its end, read `block` bytes at a time.
fn whole(f: &File, block: usize) -> Vec<u8> {
    let (mut out, mut buf) = (Vec::new(), vec![0; block]);
    loop {
        match f.read_at(&mut buf, out.len() as u64).unwrap() {
            0 => return out,
            n => out.extend_from_slice(&buf[..n]),
        }
    }
}

/// Fails with where the two differ, not with their bytes.
fn same(what: &str, got: &[u8], want: &[u8]) {
    let differ = got.iter().zip(want).position(|(a, b)| a != b);
    assert!(
        got == want,
        "{what}: {} bytes instead of {}, the first that differs: {differ:?}",
        got.len(),
        want.len()
    );
}

/// Old and new handles of one file through the kernel, over edits that make the tag longer, leave
/// its length and make it shorter, and one that takes it away.
#[test]
fn a_file_open_while_its_tags_change_is_old_or_new_and_never_both() {
    skip_without_fuse!();
    let dir = tempfile::tempdir().unwrap();
    let (src, tags) = (dir.path().join("src"), dir.path().join("tags"));
    for d in [&src, &tags] {
        std::fs::create_dir_all(d).unwrap();
    }
    let image = src.join("disc.iso");
    std::fs::copy(corpus().join(format!("images/{IMAGE}.iso")), &image).unwrap();
    // Older than the tags files, so that an edit that keeps the tag's length still moves the file's time.
    File::options()
        .write(true)
        .open(&image)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000))
        .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sacdfs")).args(["tags", "key"]).arg(&image).output().unwrap();
    assert!(out.status.success());
    let key = String::from_utf8(out.stdout).unwrap().split('\t').next().unwrap().to_owned();
    let toml = tags.join(format!("{key}.toml"));
    let write = |title: Option<&str>| match title {
        Some(t) => std::fs::write(&toml, format!("[track.1]\ntitle = \"{t}\"\n")).unwrap(),
        None => std::fs::remove_file(&toml).unwrap(),
    };
    write(Some("First"));
    let m = Mount::new(&src, &tags);

    let long = "Long ".repeat(2000);
    let steps = [Some("Second, and longer"), Some("SECOND, AND LONGER"), Some(&long), Some("Short"), None];
    for ext in ["dsf", "wav"] {
        write(Some("First"));
        let track = m.track(ext);
        wait_for("the first title", || {
            let _ = std::fs::metadata(&m.at);
            let _ = std::fs::read_dir(track.parent().unwrap()).unwrap().count();
            std::fs::read(&track).unwrap().windows(5).any(|w| w == b"First")
        });
        for (i, title) in steps.into_iter().enumerate() {
            let what = format!("{ext}, edit {i}");
            let old = std::fs::read(&track).unwrap();
            // One handle that has read to the end, and one that has read nothing.
            let (read, unread) = (File::open(&track).unwrap(), File::open(&track).unwrap());
            same(&what, &whole(&read, 64 << 10), &old);
            let before = std::fs::metadata(&track).unwrap();

            write(title);
            // The new file as a mount that never saw the old one shows it.
            let new = std::fs::read(Mount::new(&src, &tags).track(ext)).unwrap();
            assert!(new != old, "{what}: the edit changed nothing");
            wait_for(&format!("{what}: the edit"), || {
                let _ = std::fs::metadata(&m.at);
                let _ = std::fs::read_dir(track.parent().unwrap()).unwrap().count();
                let now = std::fs::metadata(&track).unwrap();
                (now.len(), now.modified().unwrap()) != (before.len(), before.modified().unwrap())
            });

            // In turns, with block sizes that end inside a page, at one, and past the file's end.
            for block in [1000, 4096, 128 << 10, 1 << 20] {
                let what = format!("{what}, blocks of {block}");
                let fresh = File::open(&track).unwrap();
                assert_eq!(fresh.metadata().unwrap().len(), new.len() as u64, "{what}: the new size");
                same(&format!("{what}: a new open"), &whole(&fresh, block), &new);
                same(&format!("{what}: the handle that had read"), &whole(&read, block), &old);
                same(&format!("{what}: the new open again"), &whole(&fresh, block), &new);
                same(&format!("{what}: the handle that had not"), &whole(&unread, block), &old);
                assert_eq!(std::fs::metadata(&track).unwrap().len(), new.len() as u64, "{what}: the size");
                same(&format!("{what}: by its path"), &std::fs::read(&track).unwrap(), &new);
            }
            drop((read, unread));
            // The kernel caches the new file from here on.
            for _ in 0..3 {
                same(
                    &format!("{what}: once the old handles are closed"),
                    &std::fs::read(&track).unwrap(),
                    &new,
                );
            }
        }
    }
}

/// What the kernel is told at each open, without a kernel: files whose tags never changed are
/// opened as ever, and the others as [`Volume`] says.
#[test]
fn only_a_file_whose_tags_changed_is_opened_another_way() {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().canonicalize().unwrap().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    let image = lib.join("disc.iso");
    link(corpus().join(format!("images/{IMAGE}.iso")), &image).unwrap();
    let id = sidecar_tags::toc_id(&image).unwrap();
    let write = |title: &str| {
        let text = format!(
            "<root><store id=\"{id}\" type=\"SACD\" version=\"1.2\"><track id=\"1\">\
             <meta name=\"title\" value=\"{title}\"/></track></store></root>"
        );
        std::fs::write(lib.join("disc.xml"), text).unwrap();
    };
    write("First");
    let tree = Tree::with_options(SourceDir::scan(&lib).unwrap(), Tuning::default(), Output::dsf_only())
        .watching(&Sidecars::none())
        .with_refresh(Duration::ZERO);
    let v = Volume::new(Arc::new(tree), Arc::new(Engine::new(1, 1 << 20).unwrap()), 2, 0, 0).unwrap();

    let find = |parent: u64, name: &OsStr| match ask(|r| v.lookup(parent, name, r)) {
        Ok(Lookup::Found(e)) => e,
        other => panic!("{name:?}: {other:?}"),
    };
    let area = find(find(ROOT, OsStr::new("disc")).attr.ino, OsStr::new("Stereo")).attr.ino;
    let listed = || {
        let l = ask(|r| v.readdir(area, r)).unwrap();
        let mut names: Vec<_> = l.entries(2).map(|(.., name)| name.to_owned()).collect();
        names.sort();
        names
    };
    let names = listed();
    let (one, two) = (find(area, &names[0]), find(area, &names[1]).attr.ino);
    let ino = one.attr.ino;
    let open = |ino| -> Opened { ask(|r| v.open_by(ino, 0, r)).unwrap() };
    let head = |o: Opened| ask(|r| v.read(ino, o.fh, 0, 64, r)).unwrap();
    let size = |fh| ask(|r| v.getattr(ino, fh, r)).unwrap();
    let edit = |title: &str| {
        let before = size(None).1;
        settle_mtime();
        write(title);
        wait_for("the edit", || {
            v.tree().sweep();
            listed();
            size(None).1 != before
        });
    };

    let old = open(ino);
    assert_eq!(old.caching, Caching::Keep);
    assert_eq!(open(two).caching, Caching::Keep);

    // The kernel cannot be told yet: read past its cache.
    edit("A second and longer title");
    assert_eq!(open(ino).caching, Caching::Direct);
    let told = Arc::new(AtomicU64::new(0));
    let count = told.clone();
    v.notices().connect(move |i| {
        assert_eq!(i, ino, "only the changed file");
        count.fetch_add(1, Ordering::SeqCst);
        true
    });
    // With a handle from before: the same, and each handle has its own size.
    let new = open(ino);
    assert_eq!((new.caching, told.load(Ordering::SeqCst)), (Caching::Direct, 1));
    let (was, now) = (size(Some(old.fh)), size(Some(new.fh)));
    assert_eq!((was.0, was.1.size), (Duration::ZERO, one.attr.size));
    assert_eq!((now.0, now.1), (Duration::ZERO, size(None).1));
    assert!(now.1.size > was.1.size);
    assert_eq!(find(area, &names[0]).ttl, Duration::ZERO);
    assert_eq!(open(two).caching, Caching::Keep, "the other file");

    // Without one: the pages are dropped until a read shows that they are gone, then kept.
    v.release(old.fh);
    assert!(size(None).0 > Duration::ZERO);
    let first = open(ino);
    assert_eq!((first.caching, told.load(Ordering::SeqCst)), (Caching::Drop, 2));
    assert_eq!(open(ino).caching, Caching::Drop);
    head(first);
    assert_eq!(open(ino).caching, Caching::Keep);
    assert_eq!(told.load(Ordering::SeqCst), 2, "not told again");

    // The handles just opened are the old ones after the next edit.
    edit("Third");
    assert_eq!(open(ino).caching, Caching::Direct);
    assert_eq!(size(Some(first.fh)).1, now.1);
}
