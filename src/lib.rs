// SPDX-License-Identifier: GPL-3.0-or-later

//! sacdfs: a read-only FUSE filesystem that shows the audio of Super Audio CD disc images
//! as DSF and WAV files, decoded (and converted to PCM) on demand by [scarletbook].
//!
//! The library holds everything but the command line, so that tests can read the files
//! without mounting: [`tree::Tree`] is the directory tree, [`track::Reader`] reads a byte
//! range of one file with an [`engine::Engine`], [`vfs::Volume`] answers the requests of any
//! front end (#22), and `fuse::SacdFs` is the Linux FUSE front end on it. [`platform`] holds
//! what differs between operating systems.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod area_data;
pub mod decode_pool;
pub mod disc;
pub mod dsf;
pub mod engine;
pub mod errlog;
pub mod fallback;
#[cfg(target_os = "linux")]
pub mod fuse;
pub mod handles;
pub mod help_json;
pub mod ident;
pub mod image_looks;
pub mod incomplete;
pub mod index_cache;
pub mod lookup;
#[cfg(feature = "man")]
pub mod man;
pub mod memory;
pub mod names;
// The NFS front end (#420): Unix only (macOS and Linux).
#[cfg(all(feature = "nfs", unix))]
pub mod nfs;
pub mod pcm;
pub mod platform;
pub mod printable;
pub mod safe_file;
pub mod serve;
pub mod sidecar;
pub mod sidecar_tags;
mod spares;
pub mod tag_bytes;
pub mod tags;
pub mod tags_cli;
pub mod trace;
pub mod track;
pub mod track_ranges;
pub mod tree;
pub mod upsample;
pub mod verify;
pub mod vfs;
pub mod warm;
pub mod watchdog;
pub mod wav;
