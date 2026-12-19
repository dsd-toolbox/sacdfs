// SPDX-License-Identifier: GPL-3.0-or-later

//! The AcoustID state file in the tags folder (`.acoustid-state`, #296, #711): `State::parse`,
//! `State::to_text`, `prints_from` and `prints_text`.
//!
//! Input: arbitrary bytes as a state file; also split on `SEP` (`0xFE`) as `(recs, rels)` for
//! `prints_from`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use sacdfs::lookup::acoustid::{self, MAX_KEPT_TRACKS, MAX_RELEASES, State};
use sacdfs_fuzz::fields;

fuzz_target!(|data: &[u8]| {
    let state = State::parse_bytes(data);
    let text = state.to_text();
    let again = State::parse_bytes(text.as_bytes());
    assert_eq!(again, state, "state did not round-trip:\n{text}");
    assert_eq!(again.to_text(), text, "state rendering is not idempotent:\n{text}");

    let [recs, rels] = fields::<2>(data);
    let (Ok(recs), Ok(rels)) = (std::str::from_utf8(recs), std::str::from_utf8(rels)) else {
        return;
    };
    if let Some(prints) = acoustid::prints_from(recs, rels) {
        assert!(prints.recordings.len() <= MAX_KEPT_TRACKS);
        assert!(prints.releases.len() <= MAX_RELEASES);
        let (r1, r2) = acoustid::prints_text(&prints);
        assert_eq!(acoustid::prints_from(&r1, &r2), Some(prints));
    }
});
