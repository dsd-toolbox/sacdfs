// SPDX-License-Identifier: GPL-3.0-or-later

//! Converts a DSD64 DSF file to a DSD128, DSD256 or DSD512 DSF file as the upsampled view of a mount
//! (`--upsample`) does, for the quality suite (`suites/sacdfs-upsample.toml`).
//!
//! ```sh
//! cargo run --release --example dsf_upsample -- --rate 128|256|512 IN.dsf OUT.dsf
//! ```
//!
//! The conversion is the engine's own file conversion with the view's options
//! (`sacdfs::upsample::options`: the defaults of the engine's command, gain -6 dB). `tests/upsample.rs`
//! holds the view's render to exactly these bytes for the plain DSF of a track, so what is measured here
//! is what a mount serves. A conversion in which a modulator reset fails, as it does in the view.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos",
    all(windows, target_arch = "x86_64", feature = "win-cachefs")
))]
fn main() {
    let mut mult = None;
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--rate" => {
                mult = match args.next().unwrap().as_str() {
                    "128" => Some(128),
                    "256" => Some(256),
                    "512" => Some(512),
                    r => panic!("rate {r}: use 128, 256 or 512"),
                };
            }
            _ if a.starts_with("--") => panic!("unknown option {a}"),
            _ => files.push(std::path::PathBuf::from(a)),
        }
    }
    let usage = "usage: dsf_upsample --rate 128|256|512 IN.dsf OUT.dsf";
    assert!(files.len() == 2, "{usage}");
    let opts = sacdfs::upsample::options(mult.expect(usage));
    let report = dsd_upsample::convert_file(&files[0], &files[1], &opts).expect("the conversion failed");
    // The view accepts DSD64 only (a track's rate); another input would measure another conversion.
    assert!(report.in_rate == 2_822_400, "the input is not DSD64 ({} Hz)", report.in_rate);
    let resets: u64 = report.counters.iter().map(|c| c.resets).sum();
    assert!(resets == 0, "a modulator reset {resets} times: the view would not keep this file");
}

#[cfg(not(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos",
    all(windows, target_arch = "x86_64", feature = "win-cachefs")
)))]
fn main() {
    eprintln!("dsf_upsample: the upsampled view's engine is not built for this platform");
    std::process::exit(2);
}
