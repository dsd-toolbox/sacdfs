// SPDX-License-Identifier: GPL-3.0-or-later

//! `--areas`: a disc with both areas shows only the chosen one, a disc with a single area keeps
//! that area, and the default shows both.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::fs;

use sacdfs::disc::Tuning;
use sacdfs::tree::{Areas, Output, SourceDir, Tree};

/// The areas (`Stereo`, `Multichannel`) that hold files, per image, with `areas`.
fn shown(images: &[&str], areas: Areas, flatten: bool) -> Vec<BTreeSet<&'static str>> {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    fs::create_dir_all(&lib).unwrap();
    let mut out = Vec::new();
    for image in images {
        let one = lib.join(image.trim_end_matches(".iso"));
        fs::create_dir_all(&one).unwrap();
        common::link(common::corpus().join("images").join(image), one.join(image)).unwrap();
    }
    let tree = Tree::with_options(SourceDir::scan(&lib).unwrap(), Tuning::default(), Output::dsf_only())
        .with_flatten(flatten)
        .with_areas(areas);
    let files = tree.all_files();
    for image in images {
        let key = image.trim_end_matches(".iso");
        let mut set = BTreeSet::new();
        for (p, _) in &files {
            let p = p.to_string_lossy();
            if !p.contains(key) {
                continue;
            }
            if p.contains("/Multichannel/") {
                set.insert("Multichannel");
            } else if p.contains("/Stereo/") {
                set.insert("Stereo");
            }
        }
        out.push(set);
    }
    out
}

const IMAGES: &[&str] = &["dsd-stereo-mch-2048.iso", "dsd-5ch-only.iso", "dsd-1ch.iso"];

#[test]
fn areas_choose_what_shows() {
    for flatten in [false, true] {
        let both = shown(IMAGES, Areas::Both, flatten);
        assert_eq!(both[0].len(), 2, "the disc with both areas shows both by default");
        let stereo = shown(IMAGES, Areas::Stereo, flatten);
        let mch = shown(IMAGES, Areas::Multichannel, flatten);
        assert_eq!(stereo[0], BTreeSet::from(["Stereo"]));
        assert_eq!(mch[0], BTreeSet::from(["Multichannel"]));
        // A disc with a single area keeps it whichever is chosen.
        for i in 1..IMAGES.len() {
            if both[i].len() == 1 {
                assert_eq!(stereo[i], both[i], "{} with stereo only", IMAGES[i]);
                assert_eq!(mch[i], both[i], "{} with multichannel only", IMAGES[i]);
            }
        }
        assert!((1..IMAGES.len()).any(|i| both[i].len() == 1), "one image has a single area");
    }
}
