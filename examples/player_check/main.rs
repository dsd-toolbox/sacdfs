// SPDX-License-Identifier: GPL-3.0-or-later

//! The player check (docs/test-plan.md, "Player check"): music servers in containers read the test corpus from a sacdfs mount,
//! and what they show is compared with the files' own tags; `mount-copy` compares the mount with a plain copy of its files in
//! two Jellyfins, covers included.
//!
//! ```text
//! cargo build --release --bins --example player_check
//! target/release/examples/player_check check SACDFS IMAGES_DIR OUT RELEASE [PLAYER...]
//! target/release/examples/player_check page OUT RELEASE [--previous docs/compatibility.md] > page.md
//! ```
//!
//! Needs Linux, rootless podman, fusermount3 and the network for the images. Exit codes of `check`:
//!
//! - 0: everything asked for ran and passed;
//! - 1: sacdfs shows something wrong: a player shows something else than the files say, or the mount did not start or no longer
//!   answers;
//! - 3: not checked: a player or its download failed, or was too slow, and the mount still answered. That says nothing about
//!   sacdfs, and it is no pass either.
//!
//! *How it tells 1 from 3:* before it says "not checked", and before it passes, it asks the mount itself ([`mount::answers`]).
//! The tool never reads the mount in its own process: a read that sacdfs has taken and never answers cannot even be killed.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

#[cfg(target_os = "linux")]
mod check;
#[cfg(target_os = "linux")]
mod copy;
#[cfg(target_os = "linux")]
mod drivers;
#[cfg(target_os = "linux")]
mod judge;
#[cfg(target_os = "linux")]
mod mount;
#[cfg(target_os = "linux")]
mod page;
#[cfg(target_os = "linux")]
mod run;
#[cfg(target_os = "linux")]
mod tags;

#[cfg(target_os = "linux")]
fn main() {
    std::process::exit(check::main());
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("player_check: Linux only");
    std::process::exit(2);
}
