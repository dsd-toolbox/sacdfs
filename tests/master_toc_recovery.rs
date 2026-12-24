// SPDX-License-Identifier: GPL-3.0-or-later

//! A disc whose first master TOC copy is damaged is served from a backup copy (#975): the
//! copies are at sectors 510, 520 and 530 (specification 1.5.3). Images are made here from corpus
//! discs by damaging only what is named; the expected result is the undamaged image's own bytes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sacdfs::disc::Tuning;
use sacdfs::engine::Engine;
use sacdfs::track::Reader;
use sacdfs::tree::{Output, SourceDir, Tree};
use sha2::{Digest, Sha256};

/// Sectors of these images are 2048 bytes; one master TOC copy has 10 of them.
const SECTOR: usize = 2048;
const COPY: [usize; 3] = [510, 520, 530];
const IMAGES: &[&str] = &["full-text.iso", "dsd-stereo-mch-2048.iso", "dsd-5ch-only.iso", "dsd-1ch.iso"];

/// The files an image serves (relative path, size and SHA-256 of every byte), in a library holding only it.
fn served(image: &Path) -> BTreeMap<PathBuf, (usize, String)> {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    fs::create_dir_all(&lib).unwrap();
    fs::copy(image, lib.join("disc.iso")).unwrap();
    let tree = Tree::with_options(SourceDir::scan(&lib).unwrap(), Tuning::default(), Output::dsf_only());
    let engine = Engine::new(2, 0).unwrap();
    tree.all_files()
        .into_iter()
        .map(|(p, f)| {
            let bytes = Reader::new(f.clone()).read(&engine, 0, f.size).unwrap().0;
            (p, (bytes.len(), Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>()))
        })
        .collect()
}

/// A damaged copy of an image; its folder goes with it when it is dropped.
struct Hurt {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

impl std::ops::Deref for Hurt {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

fn damaged(good: &[u8], what: impl FnOnce(&mut Vec<u8>)) -> Hurt {
    let mut data = good.to_vec();
    what(&mut data);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hurt.iso");
    fs::write(&path, &data).unwrap();
    Hurt { _dir: dir, path }
}

fn copy_range(n: usize) -> std::ops::Range<usize> {
    COPY[n] * SECTOR..(COPY[n] + 10) * SECTOR
}

fn pseudo_random(len: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

#[test]
fn a_damaged_first_master_toc_copy_serves_the_good_images_bytes() {
    for name in IMAGES {
        let path = common::corpus().join("images").join(name);
        let good = fs::read(&path).unwrap();
        for n in 0..3 {
            assert_eq!(&good[COPY[n] * SECTOR..COPY[n] * SECTOR + 8], b"SACDMTOC", "{name}: copy {n}");
        }
        let want = served(&path);
        assert!(!want.is_empty(), "{name} serves files");
        let cases: Vec<(&str, Hurt)> = vec![
            ("signature", damaged(&good, |d| d[copy_range(0).start..copy_range(0).start + 8].fill(0))),
            (
                "first sector",
                damaged(&good, |d| d[copy_range(0).start..copy_range(0).start + SECTOR].fill(0)),
            ),
            ("ten sectors zeroed", damaged(&good, |d| d[copy_range(0)].fill(0))),
            (
                "ten sectors random",
                damaged(&good, |d| d[copy_range(0)].copy_from_slice(&pseudo_random(10 * SECTOR))),
            ),
            ("copies 1 and 2 zeroed", damaged(&good, |d| d[copy_range(0).start..copy_range(1).end].fill(0))),
        ];
        for (what, hurt) in cases {
            assert_eq!(served(&hurt), want, "{name}: master TOC copy damaged ({what})");
        }
    }
}

#[test]
fn a_disc_with_no_good_master_toc_copy_serves_nothing() {
    let path = common::corpus().join("images/full-text.iso");
    let good = fs::read(&path).unwrap();
    let hurt = damaged(&good, |d| d[copy_range(0).start..copy_range(2).end].fill(0));
    assert!(served(&hurt).is_empty());
}
