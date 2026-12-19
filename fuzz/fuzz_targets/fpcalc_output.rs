// SPDX-License-Identifier: GPL-3.0-or-later

//! `fpcalc -json`'s output (`parse_fpcalc`, #296, #711).
//!
//! Input: raw stdout bytes from `fpcalc`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use sacdfs::lookup::fingerprint::{MAX_FINGERPRINT, parse_fpcalc};

fuzz_target!(|data: &[u8]| {
    let Ok(fp) = parse_fpcalc(data) else { return };
    assert!(!fp.is_empty());
    assert!(fp.len() <= MAX_FINGERPRINT);
    assert!(
        fp.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'+' | b'/' | b'=')),
        "malformed fingerprint accepted: {fp:?}"
    );
    let wrapped = format!(r#"{{"fingerprint":"{fp}"}}"#);
    assert_eq!(parse_fpcalc(wrapped.as_bytes()), Ok(fp));
});
