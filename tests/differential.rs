// SPDX-License-Identifier: GPL-3.0-or-later

//! Differential tests: the same image read by sacdfs and by an independent reader, pysacd 0.2.2,
//! run as a separate program. Compared per track: which tracks there are, where each starts, how
//! long it is, and the SHA-256 of each channel's audio.
//!
//! *Why that version:* it is the last with its own table-of-contents parser, demultiplexer and
//! DST decoder. From 0.3.0 pysacd reads images with scarletbook, as sacdfs does, and a comparison
//! would show nothing. `tests/corpus.rs` compares with stored results; these tests run the other
//! reader, so they also take images that no stored result covers, such as the cut ones here.
//!
//! The tests are `#[ignore]`d because they need that program. To run them:
//!
//! ```sh
//! python3 -m venv target/reference
//! target/reference/bin/pip install --no-deps --require-hashes -r .github/requirements/reference-reader.txt
//! SACDFS_REFERENCE_READER=$PWD/target/reference/bin cargo test --locked --test differential -- --ignored
//! ```
//!
//! Once asked for, nothing skips: a missing reader, another version or an empty corpus fails.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;

use sacdfs::disc::Tuning;
use sacdfs::dsf::FRAME_BYTES;
use sacdfs::engine::Engine;
use sacdfs::track::{Reader, TrackFile};
use sacdfs::tree::{SourceDir, Tree};
use serde_json::Value;

use common::*;

/// The reference reader's version, also pinned in `.github/requirements/reference-reader.txt`.
const REFERENCE_VERSION: &str = "pysacd 0.2.2";

/// A track by the name of its area's folder and its number.
type Key = (String, u32);

/// One track as a reader gives it.
#[derive(Clone, PartialEq, Eq)]
struct Track {
    /// The first frame, on the area's timeline.
    start: u64,
    /// The whole audio of each channel; its length is the track's.
    channels: Vec<Vec<u8>>,
}

type Tracks = BTreeMap<Key, Track>;

/// What a comparison found for one track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Difference {
    /// sacdfs serves the track, the reference does not.
    OnlySacdfs,
    /// The reference extracts the track, sacdfs does not list it.
    OnlyReference,
    /// Another start.
    Start,
    /// Another number of channels, another length or other bytes.
    Audio,
}
use Difference::{Audio, OnlyReference, OnlySacdfs, Start};

/// The reviewed differences on the corpus: image, area folder, track, difference. None is a fault
/// of sacdfs. An entry that no longer differs fails the test as an unlisted difference does.
const KNOWN: &[(&str, &str, u32, Difference)] = &[
    // The slots of the two areas disagree with the areas' own signatures. sacdfs names an area by
    // its slot, as the corpus expects; the reference selects areas by signature.
    ("master-areas-same-toc", "Multichannel", 1, OnlySacdfs),
    ("master-areas-same-toc", "Multichannel", 2, OnlySacdfs),
    ("master-areas-same-toc", "Multichannel", 3, OnlySacdfs),
    ("master-areas-swapped", "Stereo", 1, Audio),
    ("master-areas-swapped", "Stereo", 2, Audio),
    ("master-areas-swapped", "Stereo", 2, Start),
    ("master-areas-swapped", "Stereo", 3, OnlyReference),
    ("master-areas-swapped", "Multichannel", 1, Audio),
    ("master-areas-swapped", "Multichannel", 2, Audio),
    ("master-areas-swapped", "Multichannel", 2, Start),
    ("master-areas-swapped", "Multichannel", 3, OnlySacdfs),
    ("area-mch-signature-in-stereo-slot", "Stereo", 1, OnlySacdfs),
    ("area-mch-signature-in-stereo-slot", "Stereo", 2, OnlySacdfs),
    ("area-mch-signature-in-stereo-slot", "Stereo", 3, OnlySacdfs),
    ("area-mch-signature-in-stereo-slot", "Multichannel", 1, Audio),
    ("area-mch-signature-in-stereo-slot", "Multichannel", 2, Audio),
    ("area-mch-signature-in-stereo-slot", "Multichannel", 2, Start),
    ("area-mch-signature-in-stereo-slot", "Multichannel", 3, OnlyReference),
    // The first table of the stereo area is damaged. sacdfs serves the area from the second table
    // (scarletbook 1.5.0); the reference does not fall back. The bytes of the three tracks are
    // checked against `hostile-base` through `common::RECOVERIES`.
    ("master-toc1-garbage-toc2-ok", "Stereo", 1, OnlySacdfs),
    ("master-toc1-garbage-toc2-ok", "Stereo", 2, OnlySacdfs),
    ("master-toc1-garbage-toc2-ok", "Stereo", 3, OnlySacdfs),
    // The image ends inside the area: the reference refuses a track that it cannot read to its
    // end. sacdfs serves what is there and silence for the rest (`cut_images` checks which).
    ("area-audio-past-end", "Stereo", 2, OnlySacdfs),
    ("area-audio-past-end", "Stereo", 3, OnlySacdfs),
    ("layout-2064-truncated", "Stereo", 1, OnlySacdfs),
    ("layout-2064-truncated", "Stereo", 2, OnlySacdfs),
    ("layout-2064-truncated", "Stereo", 3, OnlySacdfs),
    ("truncated-in-audio", "Stereo", 1, OnlySacdfs),
    ("truncated-in-audio", "Stereo", 2, OnlySacdfs),
    ("truncated-in-audio", "Stereo", 3, OnlySacdfs),
    // An invalid DST frame that the reference does not detect (tests/corpus/README.md, "How the
    // corpus was made").
    ("dst-code-all-ones", "Stereo", 2, Audio),
    // Tracks that overlap: sacdfs lists no frame twice (`common::DEPARTURES`).
    ("track-starts-overlap", "Stereo", 2, OnlyReference),
    ("track-starts-overlap", "Stereo", 3, OnlyReference),
    ("track-duration-max", "Stereo", 1, Audio),
    ("track-duration-max", "Stereo", 2, Audio),
];

/// Every difference between the two readings.
fn compare(ours: &Tracks, reference: &Tracks) -> BTreeSet<(Key, Difference)> {
    let mut found = BTreeSet::new();
    for key in ours.keys().chain(reference.keys()) {
        match (ours.get(key), reference.get(key)) {
            (Some(o), Some(r)) => {
                if o.start != r.start {
                    found.insert((key.clone(), Start));
                }
                let hashes = |t: &Track| t.channels.iter().map(|c| sha256(c)).collect::<Vec<_>>();
                if hashes(o) != hashes(r) {
                    found.insert((key.clone(), Audio));
                }
            }
            (Some(_), None) => {
                found.insert((key.clone(), OnlySacdfs));
            }
            (None, _) => {
                found.insert((key.clone(), OnlyReference));
            }
        }
    }
    found
}

/// The DSF files that sacdfs serves for `image`; no tracks if it rejects it.
fn sacdfs_tracks(image: &Path) -> Tracks {
    let tree = Tree::with_tuning(SourceDir::scan(image).unwrap(), Tuning::default());
    let engine = Engine::new(1, 16 << 20).unwrap();
    let whole = |file: &std::sync::Arc<TrackFile>| {
        let reader = Reader::new(file.clone());
        let mut out = Vec::new();
        while (out.len() as u64) < file.size {
            let (data, _) = reader.read(&engine, out.len() as u64, 1 << 20).unwrap();
            assert!(!data.is_empty(), "{image:?}: a read inside the file is empty");
            out.extend_from_slice(&data);
        }
        out
    };
    tree.all_files()
        .into_iter()
        .map(|(path, file)| {
            let area = path.parent().unwrap().file_name().unwrap().to_str().unwrap().to_owned();
            let number = track_number(path.file_name().unwrap().to_str().unwrap());
            let track = Track { start: u64::from(file.start_frame), channels: dsf_channels(&whole(&file)) };
            ((area, number), track)
        })
        .collect()
}

/// The reference reader's programs.
struct Reference {
    bin: PathBuf,
}

impl Reference {
    /// The reader in `SACDFS_REFERENCE_READER`; fails if it is not there or not the pinned one.
    fn get() -> Reference {
        let bin = std::env::var_os("SACDFS_REFERENCE_READER")
            .expect("SACDFS_REFERENCE_READER is not set: see the top of tests/differential.rs");
        let reference = Reference { bin: bin.into() };
        let out = reference.run("pysacd", &["--version"], None);
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{text}");
        assert_eq!(text.lines().next(), Some(REFERENCE_VERSION), "not the pinned reference reader");
        assert!(!text.contains("scarletbook"), "the reference must not read with scarletbook: {text}");
        reference
    }

    /// Runs one of the programs. A crash is a failure, not a rejected image.
    fn run(&self, program: &str, args: &[&str], image: Option<&Path>) -> Output {
        let path = self.bin.join(program);
        let out = Command::new(&path)
            .args(args)
            .args(image)
            .output()
            .unwrap_or_else(|e| panic!("cannot run the reference reader {}: {e}", path.display()));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.code().is_some(), "{program} {args:?} {image:?} was killed: {err}");
        assert!(!err.contains("Traceback"), "{program} {args:?} {image:?} crashed: {err}");
        out
    }

    /// The table of contents; `None` if the reference rejects the image.
    fn toc(&self, image: &Path) -> Option<Value> {
        let out = self.run("pysacd", &["toc", "--json"], Some(image));
        let toc: Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{image:?}: the reference's TOC is not JSON: {e}"));
        match out.status.code() {
            Some(0) if toc["areas"].is_array() => Some(toc),
            Some(1) if toc == Value::Array(Vec::new()) => None,
            code => panic!("{image:?}: the reference ended with {code:?} and {toc}"),
        }
    }

    /// Extracts an area's tracks, or one of them, as DSF files: each channel's audio, by number.
    fn extract(&self, image: &Path, area: &str, track: Option<u64>) -> (bool, BTreeMap<u32, Vec<Vec<u8>>>) {
        let dir = tempfile::tempdir().unwrap();
        let out_dir = dir.path().to_str().unwrap();
        let number = track.map(|n| n.to_string());
        let mut args = vec!["--no-cfg", area, "-s", "-c", "--id3tag", "0", "--threads", "1", "-y", out_dir];
        if let Some(n) = &number {
            args.extend(["-t", n.as_str()]);
        }
        args.push("-i");
        let ok = self.run("pysacd-extract", &args, Some(image)).status.success();
        let mut files = Vec::new();
        dsf_files(dir.path(), &mut files);
        let read = |f: PathBuf| {
            let n = track_number(f.file_name().unwrap().to_str().unwrap());
            (n, dsf_channels(&std::fs::read(&f).unwrap()))
        };
        (ok, files.into_iter().map(read).collect())
    }

    /// What the reference makes of `image`; no tracks if it rejects it.
    fn tracks(&self, image: &Path) -> Tracks {
        let mut tracks = Tracks::new();
        let Some(toc) = self.toc(image) else { return tracks };
        let mut seen = BTreeSet::new();
        for area in toc["areas"].as_array().unwrap() {
            let (option, name) = match area["kind"].as_str().unwrap() {
                "TWOCHTOC" => ("-2", "Stereo"),
                "MULCHTOC" => ("-m", "Multichannel"),
                kind => panic!("{image:?}: the reference shows an area {kind:?}"),
            };
            // It extracts the first area of a kind.
            if !seen.insert(name) {
                continue;
            }
            let listed = area["tracks"].as_array().unwrap();
            let (ok, mut audio) = self.extract(image, option, None);
            if !ok {
                // It stops at the first track it cannot read: ask for each one on its own.
                audio.clear();
                for t in listed {
                    audio.extend(self.extract(image, option, t["number"].as_u64()).1);
                }
            }
            for (number, channels) in audio {
                let t = listed.iter().find(|t| t["number"] == number).unwrap();
                let part = |unit: &str| t["start"][unit].as_u64().unwrap();
                let start = (part("minutes") * 60 + part("seconds")) * 75 + part("frames");
                tracks.insert((name.to_owned(), number), Track { start, channels });
            }
        }
        tracks
    }
}

/// The DSF files under `dir`.
fn dsf_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            dsf_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "dsf") {
            found.push(path);
        }
    }
}

/// Runs `work` for every item on a few threads and returns the results in no order. The
/// reference is a new Python process per image, so one at a time would take minutes.
fn parallel<T: Send, R: Send>(items: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let (queue, results) = (Mutex::new(items), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let Some(item) = queue.lock().unwrap().pop() else { return };
                    let result = work(item);
                    results.lock().unwrap().push(result);
                }
            });
        }
    });
    results.into_inner().unwrap()
}

/// Every image of the corpus, good and damaged: both readers give the same tracks, starts and
/// audio, or both reject it, except for [`KNOWN`].
#[test]
#[ignore = "needs the reference reader: set SACDFS_REFERENCE_READER"]
fn corpus_agrees_with_the_reference() {
    let reference = Reference::get();
    let cases = cases();
    let images = cases.len();
    let results = parallel(cases, |case| {
        let (ours, theirs) = (sacdfs_tracks(&image(&case)), reference.tracks(&image(&case)));
        let id = case["id"].as_str().unwrap().to_owned();
        let same = ours.iter().filter(|&(k, t)| theirs.get(k) == Some(t)).count();
        let found = compare(&ours, &theirs);
        (id, same, ours.is_empty() && theirs.is_empty(), found)
    });
    let same: usize = results.iter().map(|r| r.1).sum();
    let rejected = results.iter().filter(|r| r.2).count();
    let found: BTreeSet<_> = results
        .into_iter()
        .flat_map(|(id, _, _, found)| {
            found.into_iter().map(move |((area, track), d)| (id.clone(), area, track, d))
        })
        .collect();
    let known: BTreeSet<_> =
        KNOWN.iter().map(|&(id, area, track, d)| (id.to_owned(), area.to_owned(), track, d)).collect();
    eprintln!(
        "{images} images: {same} tracks the same, {rejected} images without tracks in both, {} known differences",
        known.len()
    );
    let new: Vec<_> = found.difference(&known).collect();
    let gone: Vec<_> = known.difference(&found).collect();
    assert!(new.is_empty() && gone.is_empty(), "new differences: {new:#?}\nno longer different: {gone:#?}");
    // The corpus and both readers really took part.
    assert!(
        images >= 136 && same > 300 && rejected >= 11,
        "{images} images, {same} tracks, {rejected} rejected"
    );
}

/// Images cut short, from the end of the disc's first tables on, at sector edges and inside
/// sectors. Both readers reject the image or a track, or both give the same, with one allowed
/// difference: where the reference refuses a track, sacdfs may serve it, but every frame must
/// then be the frame that the reference reads from the whole image, or the silence of a missing one.
#[test]
#[ignore = "needs the reference reader: set SACDFS_REFERENCE_READER"]
fn cut_images_agree_with_the_reference() {
    const IMAGES: [(&str, u64); 5] = [
        ("hostile-base", 2048),
        ("dsd-stereo-mch-2054", 2054),
        ("dsd-stereo-mch-2064", 2064),
        ("dst-features-2ch-6ch", 2048),
        ("dst-stereo-5ch-2064", 2064),
    ];
    const CUTS: u64 = 12;
    let reference = Reference::get();
    let dir = tempfile::tempdir().unwrap();
    let mut units = Vec::new();
    let mut wholes = BTreeMap::new();
    for (id, sector) in IMAGES {
        let path = corpus().join("images").join(format!("{id}.iso"));
        let bytes = std::fs::read(&path).unwrap();
        let sectors = bytes.len() as u64 / sector;
        for i in 0..CUTS {
            // The first table is at sector 510.
            let at = 511 + (sectors - 512) * i / (CUTS - 1);
            units.push((id, (at * sector + (i % 2) * 1001) as usize));
        }
        wholes.insert(id, (reference.tracks(&path), bytes));
    }
    let results = parallel(units, |(id, len)| {
        let (whole, bytes) = &wholes[id];
        let path = dir.path().join(format!("{id}-{len}.iso"));
        assert!(len < bytes.len(), "{id}: a cut at {len} is no cut");
        std::fs::write(&path, &bytes[..len]).unwrap();
        let (ours, theirs) = (sacdfs_tracks(&path), reference.tracks(&path));
        std::fs::remove_file(&path).unwrap();
        let mut bad = Vec::new();
        let mut served_alone = 0;
        for (key, difference) in compare(&ours, &theirs) {
            if difference == OnlySacdfs && whole.get(&key).is_some_and(|w| only_missing(&ours[&key], w)) {
                served_alone += 1;
            } else {
                bad.push(format!("{id} cut to {len} bytes: {key:?} {difference:?}"));
            }
        }
        let same = ours.iter().filter(|&(k, t)| theirs.get(k) == Some(t)).count();
        (same, served_alone, usize::from(ours.is_empty() && theirs.is_empty()), bad)
    });
    let same: usize = results.iter().map(|r| r.0).sum();
    let served_alone: usize = results.iter().map(|r| r.1).sum();
    let rejected: usize = results.iter().map(|r| r.2).sum();
    eprintln!(
        "{} cut images: {same} tracks the same, {served_alone} that only sacdfs serves (each frame checked), \
         {rejected} images without tracks in both",
        results.len()
    );
    let bad: Vec<_> = results.iter().flat_map(|r| &r.3).collect();
    assert!(bad.is_empty(), "{bad:#?}");
    // Each kind of outcome was reached.
    assert!(same > 0 && served_alone > 0 && rejected > 0);
}

/// Whether `cut` is `whole` with nothing but missing frames: the same place, length and channels,
/// and each frame of each channel is `whole`'s or the silence that stands for a missing frame.
fn only_missing(cut: &Track, whole: &Track) -> bool {
    let frame = FRAME_BYTES as usize;
    cut.start == whole.start
        && cut.channels.len() == whole.channels.len()
        && cut.channels.iter().zip(&whole.channels).all(|(c, w)| {
            c.len() == w.len()
                && c.chunks(frame).zip(w.chunks(frame)).all(|(c, w)| c == w || c.iter().all(|&b| b == 0x69))
        })
}

/// The comparison finds planted differences: one flipped bit of audio in the image that one of
/// the two readers gets, another start, and a missing track.
#[test]
#[ignore = "needs the reference reader: set SACDFS_REFERENCE_READER"]
fn planted_differences_are_found() {
    let reference = Reference::get();
    let path = corpus().join("images/dsd-stereo-mch-2048.iso");
    let (ours, theirs) = (sacdfs_tracks(&path), reference.tracks(&path));
    assert!(theirs.len() > 1 && compare(&ours, &theirs).is_empty(), "equal before anything is planted");

    // A bit in the middle of the stereo area's first audio sector.
    let toc = reference.toc(&path).unwrap();
    let area = toc["areas"].as_array().unwrap().iter().find(|a| a["kind"] == "TWOCHTOC").unwrap();
    let at = area["track_start"].as_u64().unwrap() as usize * 2048 + 1024;
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[at] ^= 0x10;
    let dir = tempfile::tempdir().unwrap();
    let changed = dir.path().join("changed.iso");
    std::fs::write(&changed, bytes).unwrap();
    let first: Key = ("Stereo".to_owned(), 1);
    let audio = BTreeSet::from([(first.clone(), Audio)]);
    assert_eq!(compare(&sacdfs_tracks(&changed), &theirs), audio);
    assert_eq!(compare(&ours, &reference.tracks(&changed)), audio);

    let mut moved = ours.clone();
    moved.get_mut(&first).unwrap().start += 1;
    assert_eq!(compare(&moved, &theirs), BTreeSet::from([(first.clone(), Start)]));

    let mut fewer = ours.clone();
    fewer.remove(&first);
    assert_eq!(compare(&fewer, &theirs), BTreeSet::from([(first.clone(), OnlyReference)]));
    assert_eq!(compare(&theirs, &fewer), BTreeSet::from([(first, OnlySacdfs)]));
}
