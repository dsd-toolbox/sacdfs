// SPDX-License-Identifier: GPL-3.0-or-later

//! Metadata sidecars (#899): the foobar2000 "metabase" file `<image name>.xml`, read by the strict
//! reader of `sacdfs::sidecar_tags` and applied to a real disc's tracks as the mount does.
//!
//! Input: the file's bytes.

#![no_main]

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::SystemTime;

use libfuzzer_sys::fuzz_target;
use sacdfs::sidecar_tags::{self, LIMITS, MAX_BYTES};
use sacdfs::tags::{DiscTags, Key, append_frames};
use sacdfs_fuzz::{check_tag, scratch_dir, valid_toc};
use scarletbook::Slot;

fn dir() -> &'static PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| scratch_dir("sidecar_xml"))
}

fuzz_target!(|data: &[u8]| {
    let _ = sidecar_tags::sniff(data);
    let Ok(parsed) = sidecar_tags::parse(data) else { return };
    // What is accepted is within the limits.
    assert!(data.len() as u64 <= MAX_BYTES);
    assert!(parsed.tracks.len() <= LIMITS.tracks + 1);
    for list in parsed.tracks.values() {
        assert!(list.len() <= LIMITS.metas);
        assert!(list.iter().map(|(n, v, _)| n.len() + v.len()).sum::<usize>() <= LIMITS.text);
    }
    let toc = valid_toc();
    let (side, _) = sidecar_tags::apply(&parsed, toc);
    for fields in std::iter::once(&side.file.album)
        .chain(side.file.stereo.track.values())
        .chain(side.file.multichannel.track.values())
    {
        for key in fields.keys() {
            assert!(key == sacdfs::tags::ART || Key::of(key).is_some(), "{key:?}");
        }
    }
    let tags = DiscTags::new(Default::default(), SystemTime::UNIX_EPOCH, dir()).with_sidecar(side, SystemTime::UNIX_EPOCH);
    for area in &toc.areas {
        for track in &area.tracks {
            let slot: Slot = area.slot;
            if let Some(o) = tags.overrides(slot, track.number) {
                for tag in [&b""[..], &b"ID3\x04\0\0\0\0\0\0"[..]] {
                    if let Some(t) = append_frames(tag, &o) {
                        check_tag(&t);
                    }
                }
            }
        }
    }
});
