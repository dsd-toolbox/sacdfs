// SPDX-License-Identifier: GPL-3.0-or-later

//! A disc's track files share one cover picture (#798), and serve the bytes they would with a copy
//! each: the tag is what `tags::append_frames` gives, the DSF header is the one scarletbook makes
//! for that whole tag, and the audio is that of the file without a picture.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "a test fails by panicking")]

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sacdfs::disc::{Disc, Tuning};
use sacdfs::dsf;
use sacdfs::engine::Engine;
use sacdfs::tags::{self, Overrides, Store};
use sacdfs::track::{Format, Reader, TrackFile};
use sacdfs::tree::{SourceDir, Tree};
use scarletbook::output::{Format as LibFormat, Layout, RegionKind, Tags};

const IMAGE: &str = "dsd-stereo-mch-2048";

fn files(lib: &Path) -> BTreeMap<PathBuf, Arc<TrackFile>> {
    Tree::new(SourceDir::scan(lib).unwrap()).all_files().into_iter().collect()
}

/// The whole file, read `chunk` bytes at a time.
fn read_all(engine: &Engine, file: &Arc<TrackFile>, chunk: u64) -> Vec<u8> {
    let reader = Reader::new(file.clone());
    let mut out = Vec::new();
    while (out.len() as u64) < file.size {
        let (data, _) = reader.read(engine, out.len() as u64, chunk).unwrap();
        assert!(!data.is_empty());
        out.extend_from_slice(&data);
    }
    out
}

#[test]
fn files_share_the_picture_and_serve_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    let tags_dir = dir.path().join("tags");
    fs::create_dir_all(&lib).unwrap();
    fs::create_dir_all(&tags_dir).unwrap();
    let image = lib.join(format!("{IMAGE}.iso"));
    common::link(common::corpus().join("images").join(format!("{IMAGE}.iso")), &image).unwrap();
    let key = tags::disc_key(Disc::open(&image, 1, Tuning::default()).unwrap().toc());
    // An odd length and an even one: a WAV chunk of odd length has a pad byte.
    for len in [100_001usize, 100_002] {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend((png.len()..len).map(|i| (i % 251) as u8));
        fs::write(tags_dir.join("c.png"), &png).unwrap();
        let toml = |art: &str| format!("[album]\ngenre = \"Jazz\"\nTBPM = \"120\"\n{art}");
        let write = |art: &str| fs::write(tags_dir.join(format!("{key}.toml")), toml(art)).unwrap();

        write("");
        tags::install(Some(Store::new(&tags_dir)));
        let plain = files(&lib);
        write("art = \"c.png\"\n");
        tags::install(Some(Store::new(&tags_dir)));
        let art = files(&lib);
        tags::install(None);
        assert_eq!(plain.keys().collect::<Vec<_>>(), art.keys().collect::<Vec<_>>());

        // One picture for the disc: both areas, both formats.
        let first = art.values().next().unwrap().picture().unwrap().clone();
        assert_eq!(*first, png);
        assert!(art.len() >= 4 && art.values().all(|f| Arc::ptr_eq(f.picture().unwrap(), &first)));
        assert!(plain.values().all(|f| f.picture().is_none()));

        let engine = Engine::new(2, 32 << 20).unwrap();
        let picture = Overrides { art: Some(("image/png", Arc::new(png.clone()))), ..Overrides::default() };
        for (path, f) in &art {
            let p = &plain[path];
            // The picture is the last frame, so it goes after the tag that has the rest.
            let tag = tags::append_frames(&p.tag(), &picture).unwrap();
            assert!(f.tag()[..] == tag[..], "{path:?}: the tag");
            let whole = read_all(&engine, f, 1 << 20);
            let before = read_all(&engine, p, 1 << 20);
            let (h, end) = (f.header_len() as usize, f.data_end() as usize);
            assert_eq!((h, end), (p.header_len() as usize, p.data_end() as usize), "{path:?}");
            assert!(whole[h..end] == before[h..end], "{path:?}: the audio");
            if f.format() == Format::Dsf {
                let toc = f.disc.toc();
                let area = &toc.areas[f.area];
                let track = area.tracks.iter().find(|t| t.number == f.number).unwrap();
                let options = dsf::options(area, track).with_tags(Tags::Raw(tag.clone()));
                let lib = Layout::new(
                    toc,
                    area.slot,
                    track.start_frame,
                    track.end_frame(),
                    LibFormat::Dsf,
                    &options,
                )
                .unwrap();
                assert_eq!(f.size, lib.size(), "{path:?}");
                assert_eq!(whole[..h], dsf::region(&lib, RegionKind::Header)[..], "{path:?}: the header");
                assert!(whole[end..] == tag[..], "{path:?}: the end");
            } else {
                let wav = common::parse_wav(&whole);
                assert!(wav.id3.as_deref() == Some(&tag[..]), "{path:?}: the id3 chunk");
                assert_eq!(whole.len() % 2, 0, "{path:?}");
            }
            // Reads that start and end anywhere, across the audio, the tag and the picture.
            assert!(read_all(&engine, f, 65_521) == whole, "{path:?}: in small reads");
        }
    }
}
