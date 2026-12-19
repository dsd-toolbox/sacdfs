// SPDX-License-Identifier: GPL-3.0-or-later

//! `sacdfs tags fetch --acoustid` (#296, #711): whatever acoustid.org answers (lookup or error)
//! and whatever MusicBrainz answers for the releases it names, matched against a real disc's
//! areas through `Step::Fingerprint`, and the values written to a tags file.
//!
//! Input: AcoustID response(s) (multiple tracks split on `0xFF`) and a MusicBrainz release
//! response, split on `SEP` (`0xFE`).

#![no_main]

use std::time::Duration;

use libfuzzer_sys::fuzz_target;
use sacdfs::lookup::acoustid::{
    self, Error as AidError, MAX_RECORDINGS, MAX_RELEASES, MAX_RELEASES_PER_RECORDING,
};
use sacdfs::lookup::{self, AreaFacts, Client, DiscFacts, Options, Reply, Step, TrackFacts, Transport};
use sacdfs::tags::TagsFile;
use sacdfs_fuzz::{fields, valid_toc};
use scarletbook::Slot;

const TEST_KEY: &str = "TestKey123";
const TRACK_SEP: u8 = 0xFF;

struct Same<'a>(&'a [u8]);

impl Transport for Same<'_> {
    fn get(&mut self, _: &str) -> Result<Reply, String> {
        Ok(Reply { status: 200, body: self.0.to_vec(), retry_after: None })
    }
}

fn check_error(err: &AidError) {
    let (AidError::Failed(msg) | AidError::Stop(msg)) = err;
    assert!(!msg.contains(TEST_KEY), "API key leaked in error: {msg:?}");
    assert!(!msg.chars().any(char::is_control), "control character in error: {msg:?}");
}

fuzz_target!(|data: &[u8]| {
    let [aid, mb] = fields::<2>(data);

    // Non-200 path: always exercises `service_error` on arbitrary JSON.
    match acoustid::parse_response(400, aid, TEST_KEY) {
        Err(e) => check_error(&e),
        Ok(_) => panic!("HTTP 400 response unexpectedly succeeded"),
    }

    let areas: Vec<AreaFacts> = valid_toc()
        .areas
        .iter()
        .map(|a| AreaFacts {
            slot: a.slot,
            tracks: a
                .tracks
                .iter()
                .map(|t| TrackFacts {
                    number: t.number,
                    start_frame: t.start_frame,
                    duration_frames: t.duration_frames,
                    ..TrackFacts::default()
                })
                .collect(),
        })
        .collect();
    let stereo_tracks = areas.iter().find(|a| a.slot == Slot::TwoChannel).map_or(0, |a| a.tracks.len());

    let mut per_track = Vec::with_capacity(stereo_tracks);
    for body in aid.split(|&b| b == TRACK_SEP).take(stereo_tracks) {
        match acoustid::parse_response(200, body, TEST_KEY) {
            Ok(found) => {
                assert!(found.len() <= MAX_RECORDINGS);
                for (rec, rels) in &found {
                    assert!(lookup::is_mbid(rec), "non-MBID recording: {rec:?}");
                    assert!(rels.len() <= MAX_RELEASES_PER_RECORDING);
                    for rel in rels {
                        assert!(lookup::is_mbid(rel), "non-MBID release: {rel:?}");
                    }
                }
                per_track.push(found);
            }
            Err(e) => {
                check_error(&e);
                per_track.push(Vec::new());
            }
        }
    }
    per_track.resize_with(stereo_tracks, Vec::new);

    let (prints, _) = acoustid::prints_from_tracks(per_track);
    assert_eq!(prints.recordings.len(), stereo_tracks);
    assert!(prints.releases.len() <= MAX_RELEASES);
    for hit in &prints.releases {
        assert!(lookup::is_mbid(&hit.id), "non-MBID hit: {:?}", hit.id);
    }

    let facts = DiscFacts {
        numbers: Vec::new(),
        set_size: 1,
        set_position: 1,
        areas,
        album: None,
        artist: None,
        year: None,
        prints: Some(prints),
    };
    let refs: Vec<&AreaFacts> = facts.areas.iter().collect();
    let options = Options::default();
    let mut client = Client::paced(Same(mb), Duration::ZERO, Duration::ZERO);
    let Ok((found, _)) = lookup::look_up_steps(&facts, &refs, &[Step::Fingerprint], &mut client) else {
        return;
    };

    // What would be written always reads back as the same tags, and never claims a pressing.
    let planned = lookup::plan(&mut TagsFile::default(), &refs, &found, options);
    for album in [&planned.album, &planned.stereo.album, &planned.multichannel.album] {
        assert!(!album.contains_key(lookup::ALBUM_ID));
        assert!(!album.contains_key("date"));
    }
    let text = planned.to_text();
    match TagsFile::parse(&text) {
        Ok(again) => assert_eq!(again.to_text(), text),
        Err(e) => panic!("{text:?} does not read back: {e}"),
    }
});
