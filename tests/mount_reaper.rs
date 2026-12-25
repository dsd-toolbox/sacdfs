// SPDX-License-Identifier: GPL-3.0-or-later

//! A mount test that is killed, or that hangs, leaves no mount and no process (#1133): the mount reaper
//! and the time limit of `tests/common/mod.rs`. Each test here starts this test binary again for one of the
//! `victim_` tests, which mounts and then never ends, and looks at what is left after its end.
//!
//! Needs `/dev/fuse` and `fusermount3`, like `tests/mount.rs`.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ffi::OsStr;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use fuser::{Config, Filesystem, INodeNo, MountOption, ReplyEntry, Request, Session};

use common::{corpus, is_mounted, wait_for, wait_within};

/// Names the file a victim reports to. Without it a `victim_` test does nothing: they run as tests only
/// because that is how this binary starts a function of itself.
const REPORT: &str = "SACDFS_TEST_VICTIM_REPORT";
/// What a victim reports instead of hanging where nothing could free it again.
const NO_ABORT: &str = "no abort";

fn report_path() -> Option<PathBuf> {
    std::env::var_os(REPORT).map(PathBuf::from)
}

/// Writes the report in one step, so that a reader never sees half of it.
fn report(to: &Path, text: &str) {
    let part = to.with_extension("part");
    std::fs::write(&part, text).unwrap();
    std::fs::rename(&part, to).unwrap();
}

fn forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

/// Mounts with the sacdfs binary, as most mount tests do, and never ends.
#[test]
#[allow(clippy::zombie_processes)] // leaving it behind is the point
fn victim_with_a_sacdfs() {
    let Some(to) = report_path() else { return };
    common::skip_without_fuse!();
    // A space in the path: the kernel lists it escaped.
    let dir = tempfile::Builder::new().prefix("a mount ").tempdir().unwrap();
    let at = dir.path().canonicalize().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_sacdfs"))
        .env("XDG_CACHE_HOME", cache.path())
        .args(["-f", "--index-cache", "off"])
        .arg(corpus().join("images"))
        .arg(&at)
        .spawn()
        .unwrap();
    // The mount point as the kernel writes it, for `is_mounted`.
    let listed = PathBuf::from(at.to_str().unwrap().replace(' ', "\\040"));
    wait_for("the mount", || is_mounted(&listed));
    report(&to, &format!("{}\n{}", child.id(), listed.display()));
    forever();
}

/// Never answers a lookup, and reports once it has got one.
struct NoAnswer {
    to: PathBuf,
    at: PathBuf,
}

impl Filesystem for NoAnswer {
    fn lookup(&self, _req: &Request, _parent: INodeNo, _name: &OsStr, reply: ReplyEntry) {
        // Dropped, it would answer with an error.
        std::mem::forget(reply);
        report(&self.to, &format!("{}\n{}", std::process::id(), self.at.display()));
    }
}

/// Serves a mount in this process, as tests/lost_area.rs does, and waits for an answer from it that does
/// not come: SIGKILL alone does not end this program.
#[test]
fn victim_stuck_on_its_own_mount() {
    let Some(to) = report_path() else { return };
    common::skip_without_fuse!();
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().canonicalize().unwrap();
    let mut config = Config::default();
    config.mount_options = vec![MountOption::RO, MountOption::FSName("sacdfs-stuck-test".to_owned())];
    let fs = NoAnswer { to: to.clone(), at: at.clone() };
    let _session = Session::new(fs, &at, &config).unwrap().spawn().unwrap();
    if !can_abort(&at) {
        report(&to, NO_ABORT);
        return;
    }
    let _ = std::fs::metadata(at.join("x"));
    forever();
}

/// Whether this user can abort the connection of the FUSE mount at `at`.
fn can_abort(at: &Path) -> bool {
    let info = std::fs::read_to_string("/proc/self/mountinfo").unwrap();
    let line = info.lines().find(|l| l.split(' ').nth(4) == at.to_str()).unwrap();
    let minor = line.split(' ').nth(2).unwrap().split_once(':').unwrap().1;
    let abort = format!("/sys/fs/fuse/connections/{minor}/abort");
    std::fs::OpenOptions::new().write(true).open(abort).is_ok()
}

/// A victim that has mounted: its program, and what it reported.
struct Victim {
    program: Child,
    /// The process that serves the mount.
    server: u32,
    at: PathBuf,
    log: PathBuf,
    _dir: tempfile::TempDir,
}

/// Starts the test `name` of this binary as a victim, with the time limit `limit` if given. `None` if it
/// cannot be freed here once it hangs.
fn start(name: &str, limit: Option<u32>) -> Option<Victim> {
    let dir = tempfile::tempdir().unwrap();
    let (to, log) = (dir.path().join("report"), dir.path().join("log"));
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", name, "--nocapture"])
        .env(REPORT, &to)
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap());
    if let Some(s) = limit {
        cmd.env(common::HOLD_LIMIT_VAR, s.to_string());
    }
    let mut program = cmd.spawn().unwrap();
    wait_for("the victim's report", || to.exists());
    let text = std::fs::read_to_string(&to).unwrap();
    if text == NO_ABORT {
        wait_within(&mut program, "the victim");
        return None;
    }
    let (server, at) = text.split_once('\n').unwrap();
    let v = Victim { program, server: server.parse().unwrap(), at: PathBuf::from(at), log, _dir: dir };
    // Else the checks after its end would pass for nothing.
    assert!(is_mounted(&v.at) && runs(v.server));
    Some(v)
}

/// Whether process `pid` runs; a zombie that nobody has reaped yet does not count.
fn runs(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|s| s.rsplit_once(") ").is_some_and(|(_, rest)| !rest.starts_with('Z')))
}

/// Waits for the victim's program to end by SIGKILL and checks that nothing of it is left. Returns its
/// standard error, with the reaper's.
fn nothing_left(mut v: Victim) -> String {
    let status = wait_within(&mut v.program, "the victim");
    assert_eq!(status.signal(), Some(9), "{status}");
    wait_for("the mount to go", || !is_mounted(&v.at));
    wait_for("the process to go", || !runs(v.server));
    // The victim's own folder, which holds all its temporary ones.
    let own = v.at.parent().unwrap();
    assert!(own.file_name().unwrap().to_str().unwrap().starts_with("sacdfs-test."), "{}", own.display());
    wait_for("the temporary folder to go", || !own.exists());
    std::fs::read_to_string(&v.log).unwrap()
}

#[test]
fn a_killed_test_leaves_no_mount_and_no_sacdfs() {
    common::skip_without_fuse!();
    let mut v = start("victim_with_a_sacdfs", None).unwrap();
    v.program.kill().unwrap();
    let log = nothing_left(v);
    assert!(log.contains("mount-reaper: killed process"), "{log}");
}

/// The case of #1133: SIGKILL, from outside or at the time limit, is not enough here; the mount's connection
/// has to be aborted.
#[test]
fn a_test_stuck_on_its_own_mount_ends_when_killed_and_at_the_time_limit() {
    common::skip_without_fuse!();
    let Some(mut v) = start("victim_stuck_on_its_own_mount", None) else {
        common::skip!(common::NO_FUSE_ABORT);
    };
    v.program.kill().unwrap();
    let log = nothing_left(v);
    assert!(log.contains("mount-reaper: ended the mount"), "{log}");

    let log = nothing_left(start("victim_stuck_on_its_own_mount", Some(limit())).unwrap());
    assert!(log.contains("TIME LIMIT: victim_stuck_on_its_own_mount ran for more than"), "{log}");
    assert!(log.contains("mount-reaper: ended the mount"), "{log}");
}

#[test]
fn a_test_that_hangs_is_ended_at_the_time_limit() {
    common::skip_without_fuse!();
    let log = nothing_left(start("victim_with_a_sacdfs", Some(limit())).unwrap());
    assert!(log.contains("TIME LIMIT: victim_with_a_sacdfs ran for more than"), "{log}");
    assert!(log.contains("mount-reaper: killed process"), "{log}");
}

/// The time limit for a victim, in seconds: long enough for it to mount and report on a loaded runner.
fn limit() -> u32 {
    10 * common::time_scale()
}
