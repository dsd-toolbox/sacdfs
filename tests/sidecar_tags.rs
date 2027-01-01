// SPDX-License-Identifier: GPL-3.0-or-later

//! Tag corrections from a metadata sidecar (#899): the foobar2000 file `<image name>.xml` next to
//! an image changes only the tag of the files sacdfs serves, never the audio; a sidecar of
//! another disc, or one that does not read, changes nothing; an edit is served at once (a new
//! size, mtime and generation); and the file is not shown beside the image.

#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "a test fails by panicking")]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sacdfs::disc::Tuning;
use sacdfs::engine::Engine;
use sacdfs::sidecar::Sidecars;
use sacdfs::sidecar_tags;
use sacdfs::track::{Reader, TrackFile};
use sacdfs::tree::{Node, Output, SourceDir, Tree};

const IMAGE: &str = "dsd-stereo-mch-2048";

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// The tests change files by name under one process-wide registry: one at a time.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A library with the image `lib/disc.iso`.
fn library() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().canonicalize().unwrap().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    common::link(common::corpus().join("images").join(format!("{IMAGE}.iso")), lib.join("disc.iso")).unwrap();
    (dir, lib)
}

fn watching(lib: &Path) -> Tree {
    Tree::with_options(SourceDir::scan(lib).unwrap(), Tuning::default(), Output::dsf_only())
        .watching(&Sidecars::none())
        .with_refresh(Duration::ZERO)
}

type Files = BTreeMap<PathBuf, (Arc<TrackFile>, Vec<u8>, u64)>;

/// Every file of the tree: its bytes and generation, by path.
fn files(tree: &Tree) -> Files {
    let engine = Engine::new(2, 32 << 20).unwrap();
    tree.all_files()
        .into_iter()
        .map(|(p, f)| {
            let (bytes, _) = Reader::new(f.clone()).read(&engine, 0, f.size).unwrap();
            let generation = tree.generation(&Node::File(f.clone()));
            (p, (f, bytes, generation))
        })
        .collect()
}

fn sidecar(id: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<root><store id=\"{id}\" type=\"SACD\" version=\"1.2\">{body}</store></root>"
    )
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n a tiny not-quite PNG";

fn b64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[test]
fn a_sidecar_changes_the_tag_and_never_the_audio() {
    let _g = serial();
    let (_dir, lib) = library();
    let before = files(&watching(&lib));
    assert!(before.len() >= 4);
    let id = sidecar_tags::toc_id(&lib.join("disc.iso")).unwrap();
    assert_eq!(id.len(), 32);

    // Track 1 of the first area gets a title, the disc a genre and a picture, and the first
    // track of the other area a title of its own.
    let first_area_tracks =
        sacdfs::disc::Disc::open(&lib.join("disc.iso"), 0, Tuning::default()).unwrap().toc().areas[0]
            .tracks
            .len();
    let body = format!(
        "<track id=\"0\"><meta name=\"genre\" value=\"Sidecar Jazz\"/></track>\
         <track id=\"1\"><meta name=\"title\" value=\"Corrected Title\"/><replaygain name=\"replaygain_track_gain\" value=\"-6.20 dB\"/></track>\
         <track id=\"{}\"><meta name=\"title\" value=\"Other Area Title\"/></track>\
         <albumart id=\"3\">{}</albumart>",
        first_area_tracks + 1,
        b64(PNG)
    );
    std::fs::write(lib.join("disc.xml"), sidecar(&id, &body)).unwrap();
    let after = files(&watching(&lib));
    assert_eq!(after.len(), before.len());
    let (mut titled, mut other) = (0, 0);
    for (p, (f, bytes, generation)) in &after {
        let (g, old, old_gen) = &before[p];
        let s = p.to_string_lossy();
        assert_ne!(generation, old_gen, "{s}");
        assert!(has(bytes, b"Sidecar Jazz"), "{s}");
        assert!(has(bytes, PNG), "{s}: the picture");
        // The audio is the same: only the tag differs, and the size by the tag's size alone.
        let (h, e) = (f.header_len() as usize, f.data_end() as usize);
        assert_eq!(bytes[h..e], old[h..e], "{s}");
        assert_eq!(f.header_len(), g.header_len(), "{s}");
        assert_eq!(f.size - f.data_end(), f.tag().len() as u64, "{s}");
        assert_eq!(f.size - g.size, f.tag().len() as u64 - g.tag().len() as u64, "{s}");
        titled += usize::from(has(bytes, b"Corrected Title"));
        other += usize::from(has(bytes, b"Other Area Title"));
    }
    assert_eq!((titled, other), (1, 1));
}

#[test]
fn standard_frames_reach_the_file_beside_a_long_fingerprint() {
    // 1204: a fingerprint of a long track is about 4 KB of text; the limits on a track stay as they are.
    let _g = serial();
    let (_dir, lib) = library();
    let before = files(&watching(&lib));
    let id = sidecar_tags::toc_id(&lib.join("disc.iso")).unwrap();
    let print = "AQADtEmUaEkS".repeat(350);
    assert!(print.len() > 4096);
    let body = format!(
        "<track id=\"0\"><meta name=\"originalyear\" value=\"1959\"/>\
         <meta name=\"originaldate\" value=\"1959-08-17\"/><meta name=\"bpm\" value=\"136\"/>\
         <meta name=\"initialkey\" value=\"Gm\"/><meta name=\"isrc\" value=\"USSM15900113\"/>\
         <meta name=\"musicbrainz_releasegroupid\" value=\"a-release-group\"/>\
         <meta name=\"acoustid_id\" value=\"an-acoustid\"/>\
         <meta name=\"acoustid_fingerprint\" value=\"{print}\"/></track>"
    );
    std::fs::write(lib.join("disc.xml"), sidecar(&id, &body)).unwrap();
    let after = files(&watching(&lib));
    assert_eq!(after.len(), before.len());
    for (p, (f, bytes, _)) in &after {
        let s = p.display();
        let (_, old, _) = &before[p];
        let (h, e) = (f.header_len() as usize, f.data_end() as usize);
        assert!(bytes[h..e] == old[h..e], "{s}: the audio");
        let frames = sacdfs::verify::id3::frames(&bytes[e..]);
        for (key, want) in [
            ("TDOR", "1959-08-17"),
            ("TBPM", "136"),
            ("TKEY", "Gm"),
            ("TSRC", "USSM15900113"),
            ("TXXX:MusicBrainz Release Group Id", "a-release-group"),
            ("TXXX:Acoustid Id", "an-acoustid"),
            ("TXXX:Acoustid Fingerprint", print.as_str()),
        ] {
            let got: Vec<&str> = frames.iter().filter(|f| f.key == key).map(|f| f.value.as_str()).collect();
            assert_eq!(got, [want], "{s}: {key}");
        }
    }
}

#[test]
fn the_first_sidecar_is_noticed_while_mounted() {
    // One tree all along, first without any sidecar (#1034: nothing is made for that case).
    let _g = serial();
    let (_dir, lib) = library();
    let tree = watching(&lib);
    let id = sidecar_tags::toc_id(&lib.join("disc.iso")).unwrap();
    let genre = |name: &str| {
        sidecar(&id, &format!("<track id=\"0\"><meta name=\"genre\" value=\"{name}\"/></track>"))
    };
    let plain = files(&tree);
    for name in ["First Genre", "Another Genre"] {
        std::fs::write(lib.join("disc.xml"), genre(name)).unwrap();
        let now = files(&tree);
        assert_eq!(now.len(), plain.len());
        assert!(now.values().all(|(_, bytes, _)| has(bytes, name.as_bytes())), "{name}");
    }
    std::fs::remove_file(lib.join("disc.xml")).unwrap();
    for (p, (_, bytes, _)) in files(&tree) {
        assert!(bytes == plain[&p].1, "{}: as before once the sidecar is gone", p.display());
    }
}

#[test]
fn a_sidecar_that_does_not_apply_changes_nothing() {
    let _g = serial();
    let (_dir, lib) = library();
    let before = files(&watching(&lib));
    let id = sidecar_tags::toc_id(&lib.join("disc.iso")).unwrap();
    let title = "<track id=\"1\"><meta name=\"title\" value=\"Never Shown\"/></track>";
    let foreign = "0123456789ABCDEF0123456789ABCDEF";
    for (what, text) in [
        ("another disc", sidecar(foreign, title)),
        ("not a store", "<SacdId3Overlay version=\"1.0\"/>".to_owned()),
        ("a DOCTYPE", format!("<!DOCTYPE x [<!ENTITY a \"b\">]>{}", sidecar(&id, title))),
        ("a broken file", sidecar(&id, "<track id=\"1\"><meta name=\"title\" value=\"Never Shown\"/>")),
        ("not UTF-8", String::new()),
    ] {
        let mut bytes = text.into_bytes();
        if what == "not UTF-8" {
            bytes = b"<root><store id=\"\xff\"".to_vec();
        }
        std::fs::write(lib.join("disc.xml"), bytes).unwrap();
        let after = files(&watching(&lib));
        for (p, (_, bytes, generation)) in &after {
            assert_eq!((bytes, generation), (&before[p].1, &before[p].2), "{what}: {p:?}");
        }
    }
}

#[test]
fn an_edit_is_served_at_once() {
    let _g = serial();
    let (_dir, lib) = library();
    let id = sidecar_tags::toc_id(&lib.join("disc.iso")).unwrap();
    let tree = watching(&lib);
    let first = |tree: &Tree| {
        let (_, f) = tree.all_files().into_iter().next().expect("a track file");
        let (bytes, _) = Reader::new(f.clone()).read(&Engine::new(1, 1 << 20).unwrap(), 0, f.size).unwrap();
        (f.size, tree.mtime(&Node::File(f.clone())), tree.generation(&Node::File(f)), bytes)
    };
    let until = |what: &str, shown: &dyn Fn(&[u8]) -> bool| {
        let start = std::time::Instant::now();
        loop {
            tree.sweep();
            let got = first(&tree);
            if shown(&got.3) {
                return got;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "the tree never showed {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let (size0, mtime0, gen0, bytes0) = first(&tree);
    assert!(!has(&bytes0, b"First Edit"));

    let write = |title: &str| {
        let body = format!("<track id=\"0\"><meta name=\"album\" value=\"{title}\"/></track>");
        std::fs::write(lib.join("disc.xml"), sidecar(&id, &body)).unwrap();
    };
    write("First Edit");
    let (size1, mtime1, gen1, _) = until("the sidecar", &|b| has(b, b"First Edit"));
    assert!(mtime1 >= mtime0 && gen1 != gen0, "{size0} {size1}");

    write("Second Edit, longer");
    let (size2, mtime2, gen2, _) = until("the edit", &|b| has(b, b"Second Edit, longer"));
    assert!(size2 > size1 && mtime2 >= mtime1 && gen2 != gen1);

    std::fs::remove_file(lib.join("disc.xml")).unwrap();
    let (size3, _, _, bytes3) = until("the sidecar gone", &|b| !has(b, b"Second Edit"));
    assert_eq!(size3, size0);
    assert_eq!(bytes3, bytes0);
}

#[test]
fn a_matching_sidecar_is_not_listed() {
    let _g = serial();
    let (_dir, lib) = library();
    let id = sidecar_tags::toc_id(&lib.join("disc.iso")).unwrap();
    std::fs::write(lib.join("disc.xml"), sidecar(&id, "")).unwrap();
    std::fs::write(lib.join("other.xml"), "<note/>").unwrap();
    std::fs::write(lib.join("notes.txt"), "text").unwrap();
    let dir = SourceDir::scan_with(&lib, &Sidecars::parse("all").unwrap(), None).unwrap();
    let names: Vec<String> = dir.sidecars.iter().map(|s| s.name.to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["notes.txt", "other.xml"]);
}
