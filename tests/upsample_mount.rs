// SPDX-License-Identifier: GPL-3.0-or-later

//! The upsampled view on a REAL mount: a view file held open while its image is replaced (issue
//! #641, the view's half). The node number of a view file is the same before and after (it is made from
//! the image's name, the track and the rate), and the bytes behind it change, so the kernel must be told
//! one fixed generation for it: a number that returns with another generation makes the kernel mark the old
//! inode bad, and every reader holding it gets EIO even though sacdfs still has the old file.
//!
//! Hold a view file open, replace the image under it, wait for the listing to change, read the held
//! descriptor: it gives the OLD bytes or an error, never a mix of old and new; and a new open gives the
//! NEW file's bytes (equal to what the engine makes of the new image).
//!
//! Needs `/dev/fuse` and `fusermount3`, like `tests/mount.rs`: it skips without them (the lab runs it).

#![cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use sacdfs::engine::Engine;
use sacdfs::tree::{Node, ROOT, SourceDir, Tree};
use sacdfs::upsample::cache::{Cache, Limits};
use sacdfs::upsample::{EngineRenderer, Setup};

struct Mount {
    child: Option<Child>,
    at: PathBuf,
}

impl Mount {
    fn new(source: &Path, at: &Path, cache_home: &Path, upsample_cache: &Path) -> Mount {
        let child = Command::new(env!("CARGO_BIN_EXE_sacdfs"))
            .env("XDG_CACHE_HOME", cache_home)
            .arg("-f")
            .args(["--upsample", "dsd128", "--upsample-keep-free-gb", "0", "--index-cache", "off"])
            .arg("--upsample-cache")
            .arg(upsample_cache)
            .arg(source)
            .arg(at)
            .spawn()
            .unwrap();
        let at = at.canonicalize().unwrap();
        let m = Mount { child: Some(child), at };
        wait_for("the mount", || is_mounted(&m.at));
        m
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

/// The first DSF file of the view folder of the (only) image, and its name.
fn first_view_file(at: &Path) -> Option<PathBuf> {
    let folder = std::fs::read_dir(at).ok()?.next()?.ok()?.path().join("Stereo [DSD128]");
    let mut names: Vec<PathBuf> = std::fs::read_dir(folder).ok()?.map(|e| e.unwrap().path()).collect();
    names.sort();
    names.into_iter().next()
}

/// The bytes the engine makes of the first view file of the image `img`, in this process.
fn oracle(img: &Path, dir: &Path) -> Vec<u8> {
    let engine = Arc::new(Engine::new(2, 1 << 22).unwrap());
    let cache = Cache::open(
        &dir.join("oracle-cache"),
        Limits::new(1 << 30, 0),
        Duration::from_secs(60),
        1,
        Arc::new(EngineRenderer { engine }),
    )
    .unwrap();
    let setup = Arc::new(Setup { mults: vec![128], cache });
    let tree = Tree::new(SourceDir::scan(img).unwrap()).with_upsample(Some(setup));
    let image = tree.children(ROOT).unwrap()[0].ino;
    let folder = tree
        .children(image)
        .unwrap()
        .iter()
        .find(|e| e.name.to_string_lossy().contains("[DSD128]"))
        .unwrap()
        .clone();
    let mut files = tree.children(folder.ino).unwrap().to_vec();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let Node::Up(up) = &*tree.get(files[0].ino).unwrap() else { panic!("not a view file") };
    let out = up.read(0, up.plan.size).unwrap();
    tree.close_upsample();
    out
}

#[test]
fn a_view_file_held_open_survives_its_image_being_replaced() {
    skip_without_fuse!();
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let (lib, mnt, home) = (dir.path().join("lib"), dir.path().join("mnt"), dir.path().join("home"));
    for d in [&lib, &mnt, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    let by_id = |id: &str| image(&cases().into_iter().find(|c| c["id"] == id).unwrap());
    let (old_img, new_img) = (by_id("dsd-stereo-mch-2048"), by_id("dst-features-2ch-6ch"));
    std::fs::copy(&old_img, lib.join("disc.iso")).unwrap();
    let m = Mount::new(&lib, &mnt, &home, &dir.path().join("view-cache"));

    // Before: the whole first view file once (the OLD bytes), and a second descriptor held open.
    let old_path = first_view_file(&m.at).expect("the view folder");
    let old = std::fs::read(&old_path).unwrap();
    assert!(old.len() > 92);
    let mut held = std::fs::File::open(&old_path).unwrap();
    let mut first = [0u8; 4096];
    held.read_exact(&mut first).unwrap();
    assert_eq!(first[..], old[..4096]);

    // The image is replaced under the mount (a new file moved over the old name).
    let staged = lib.join("disc.iso.new");
    std::fs::copy(&new_img, &staged).unwrap();
    std::fs::rename(&staged, lib.join("disc.iso")).unwrap();

    // The listing changes (the source is looked at again): wait for another first file there.
    let start = Instant::now();
    let new_path = loop {
        if let Some(p) = first_view_file(&m.at) {
            let same =
                p == old_path && std::fs::metadata(&p).map(|x| x.len() == old.len() as u64).unwrap_or(true);
            if !same {
                break p;
            }
        }
        assert!(start.elapsed() < Duration::from_secs(60), "the listing never showed the new image");
        std::thread::sleep(Duration::from_millis(250));
    };

    // The held descriptor: the old bytes, or an error. Never a mix.
    held.seek(SeekFrom::Start(0)).unwrap();
    let mut got = Vec::new();
    match held.read_to_end(&mut got) {
        Ok(_) => assert!(
            got == old,
            "a read of the held file after the image was replaced gave neither the old bytes nor an error"
        ),
        Err(e) => eprintln!("the held file now fails with {e}: allowed (never a mix)"),
    }

    // A new open gives the new file: what the engine makes of the new image.
    let want = oracle(&new_img, dir.path());
    let stat_len = std::fs::metadata(&new_path).map(|m| m.len()).ok();
    let now = std::fs::read(&new_path).unwrap();
    // What this run saw, for a failure to be read from its output: the names, the sizes the kernel
    // reports, and what the bytes are (the old file's, the new one's, or neither).
    let first_diff = |a: &[u8], b: &[u8]| a.iter().zip(b).position(|(x, y)| x != y);
    eprintln!(
        "same name: {}; kernel size of the new path: {stat_len:?}; read {} bytes; the old file was {} bytes, the new one is {}; \
         equals old: {}; equals new: {}; first byte that differs from the new: {:?}",
        new_path == old_path,
        now.len(),
        old.len(),
        want.len(),
        now == old,
        now == want,
        first_diff(&now, &want),
    );
    assert_eq!(
        now.len(),
        want.len(),
        "a new open read {} bytes (the old file's length was {})",
        now.len(),
        old.len()
    );
    assert_eq!(now, want, "a new open did not give the new image's bytes");

    // Old and new share one inode, so one page cache. Read the held descriptor and a NEWLY
    // opened one in alternation, a block at a time: every block of the new one must be exactly
    // the new file's (no old bytes through the cache); the held one gives its old bytes or an
    // error, never the new ones (Security Auditor, review 3).
    const BLOCK: usize = 64 * 1024;
    let mut fresh = std::fs::File::open(&new_path).unwrap();
    let mut held_ok = true;
    let blocks = want.len().div_ceil(BLOCK).min(64);
    for i in 0..blocks {
        let at = (i * BLOCK) as u64;
        let mut a = vec![0u8; BLOCK];
        held.seek(SeekFrom::Start(at)).unwrap();
        if held_ok {
            match held.read(&mut a) {
                Ok(n) => {
                    // Past the old file's end the old file has nothing: end of file, or an error.
                    let from = (at as usize).min(old.len());
                    let to = (at as usize + n).min(old.len());
                    assert!(
                        n == 0 || (at as usize + n <= old.len() && a[..n] == old[from..to]),
                        "block {i}: the held descriptor gave {n} bytes at {at} that are not the old file's"
                    );
                }
                Err(e) => {
                    eprintln!("block {i}: the held file fails with {e}: allowed");
                    held_ok = false;
                }
            }
        }
        let mut b = vec![0u8; BLOCK];
        fresh.seek(SeekFrom::Start(at)).unwrap();
        let mut n = 0;
        while n < BLOCK && at as usize + n < want.len() {
            let k = fresh.read(&mut b[n..]).unwrap();
            if k == 0 {
                break;
            }
            n += k;
        }
        assert_eq!(
            b[..n],
            want[at as usize..at as usize + n],
            "block {i}: the newly opened descriptor did not give exactly the new file's bytes"
        );
    }
}
