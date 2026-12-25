// SPDX-License-Identifier: GPL-3.0-or-later

//! Helpers shared by the integration tests: skips, FUSE mounts, replies of the core's API, the
//! corpus manifest and DSF decoding.

#![allow(dead_code, unused_macros, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use sacdfs::vfs::{DataReply, Error, Reply};
use sacdfs::watchdog::Fail;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The reason [`skip_without_fuse!`] gives.
pub const NO_FUSE: &str = "no /dev/fuse or fusermount3";

/// Whether the FUSE tests can run here. `SACDFS_FUSE_TESTS=1`, as CI sets, makes a missing FUSE
/// fail instead of skip.
pub fn fuse_available() -> bool {
    let ok = Path::new("/dev/fuse").exists()
        && Command::new("fusermount3").arg("-V").output().is_ok_and(|o| o.status.success());
    if !ok && std::env::var_os("SACDFS_FUSE_TESTS").is_some_and(|v| v == "1") {
        panic!("SACDFS_FUSE_TESTS=1 but /dev/fuse or fusermount3 is missing");
    }
    ok
}

/// Prints a test's skip in the form `scripts/check_skips.py` reads (#207). It goes to stderr
/// directly because libtest's capture takes only what the print macros write: a skip shows in
/// every run, and in CI's job summary, although libtest calls the test `ok`.
pub fn report_skip(test: &str, reason: &str) {
    std::io::stderr().write_all(format!("SKIPPED {test}: {reason}\n").as_bytes()).unwrap();
}

/// The enclosing test as `binary::function`. Not the thread's name: with `--test-threads=1`, as
/// `scripts/leak-check.sh` runs them, a test runs on the main thread.
macro_rules! test_name {
    () => {{
        fn f() {}
        let name = std::any::type_name_of_val(&f);
        name.strip_suffix("::f").unwrap_or(name)
    }};
}

/// Skips the enclosing test: reports it, and returns. Every guard goes through this, and a skip
/// that CI's jobs may have is listed in `tests/expected-skips.json`.
macro_rules! skip {
    ($reason:expr) => {{
        $crate::common::report_skip($crate::common::test_name!(), $reason);
        return;
    }};
}

/// Orders the FUSE tests of one test binary (#305). A forked child holds a copy of every file
/// descriptor of its parent until it execs, and its exec closes the copies of the close-on-exec
/// ones. Closing a file on a FUSE mount waits for the mount's daemon to answer `FLUSH`. So when a
/// test holds a stopped daemon (`SIGSTOP`), a child forked by any test thread that has a file open
/// on that mount, or is opening one, blocks in `exec`, and so does the thread that spawned it.
/// Every FUSE test therefore runs shared (many at once), and a test that stops a daemon runs
/// exclusive, with no other FUSE test in progress: nothing else has a descriptor on its mount
/// to hand to a child. A test that needs no FUSE but spawns processes holds it shared too
/// ([`spawns_children!`], #335): its children are the ones that would inherit the descriptor.
pub static FUSE_TESTS: std::sync::RwLock<()> = std::sync::RwLock::new(());

/// How long a test waits for [`FUSE_TESTS`] before it fails (times the time scale). Every test
/// that holds it ends within minutes, so a longer wait means a holder is stuck (#602: 15 tests
/// waited for over an hour, until the job's limit). 30 min: on a loaded runner the shared tests of
/// tests/mount.rs ran for 10 min together, and the 10 min limit failed the two exclusive ones.
const FUSE_LOCK_LIMIT: Duration = Duration::from_secs(1800);

/// The tests that hold [`FUSE_TESTS`] now, with how: named in the failure of one that waits too long.
static FUSE_HOLDERS: std::sync::Mutex<Vec<(String, &'static str, Instant)>> =
    std::sync::Mutex::new(Vec::new());

/// How long one test may hold [`FUSE_TESTS`] (times the time scale) before its test program is ended
/// (#1133): a mount test that hangs must not keep its mount until somebody finds it. Below
/// [`FUSE_LOCK_LIMIT`], so that the test that hangs is named before those that wait for it fail, and
/// above the 10 min that the tests of tests/mount.rs took on a loaded runner.
const FUSE_HOLD_LIMIT: Duration = Duration::from_secs(1200);

/// Overrides [`FUSE_HOLD_LIMIT`], in seconds: for the test of the limit (tests/mount_reaper.rs).
pub const HOLD_LIMIT_VAR: &str = "SACDFS_TEST_HOLD_LIMIT";

/// Starts the thread that ends this program when a test holds [`FUSE_TESTS`] beyond the limit, once.
/// A stuck thread cannot be ended alone, so the whole program goes, and the mount reaper
/// ([`arm_mount_reaper`]) ends its mounts.
fn watch_hold_limit() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let limit = std::env::var(HOLD_LIMIT_VAR)
            .ok()
            .and_then(|v| v.parse().ok())
            .map_or(FUSE_HOLD_LIMIT * time_scale(), Duration::from_secs);
        let watch = move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let held = FUSE_HOLDERS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((name, ..)) = held.iter().find(|(_, _, since)| since.elapsed() > limit) {
                let text = format!(
                    "TIME LIMIT: {name} ran for more than {} s; ending this test program\n",
                    limit.as_secs()
                );
                let _ = std::io::stderr().write_all(text.as_bytes());
                end_this_program();
            }
        };
        std::thread::Builder::new().name("hold-limit".to_owned()).spawn(watch).unwrap();
    });
}

/// Ends this program with SIGKILL. Not with an abort: a core dump waits for every thread, also for one
/// that is stuck on a mount. Not with `kill`: a forked child that holds a file on that mount can block
/// before its exec (see [`FUSE_TESTS`]).
fn end_this_program() -> ! {
    #[cfg(unix)]
    #[allow(unsafe_code)]
    // SAFETY: a signal to this process itself; no memory is involved.
    unsafe {
        libc::kill(libc::getpid(), libc::SIGKILL);
    }
    std::process::abort()
}

/// Puts all further temporary folders of this program into one of its own and starts
/// `mount-reaper.sh` for it, once (#1133). When this program ends in whatever way, SIGKILL included, the
/// reaper ends the mounts and the sacdfs processes that are left below that folder. The `Drop` guards
/// of the tests do that for a test that fails, but none of them runs in a program that is killed.
/// [`skip_without_fuse!`] calls it, so a test makes its temporary folders after that, with `tempfile`.
pub fn arm_mount_reaper() {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::{fs::PermissionsExt, process::CommandExt};
        static REAPER: std::sync::OnceLock<std::process::Child> = std::sync::OnceLock::new();
        REAPER.get_or_init(|| {
            // 0711: the folders in it are private themselves, and a test may open one to another user.
            let dir = tempfile::Builder::new()
                .prefix("sacdfs-test.")
                .permissions(std::fs::Permissions::from_mode(0o711))
                .tempdir()
                .unwrap()
                .keep()
                .canonicalize()
                .unwrap();
            // A process group of its own: a Ctrl-C or a `timeout` that ends the tests must not end it.
            let reaper = Command::new("sh")
                .args(["-c", include_str!("mount-reaper.sh"), "mount-reaper"])
                .arg(std::process::id().to_string())
                .arg(&dir)
                .current_dir("/")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .process_group(0)
                .spawn()
                .unwrap();
            tempfile::env::override_temp_dir(&dir).unwrap();
            reaper
        });
    }
}

fn thread_name() -> String {
    std::thread::current().name().unwrap_or("?").to_owned()
}

/// A hold of [`FUSE_TESTS`]: the lock guard, and the entry in [`FUSE_HOLDERS`] until it drops.
pub struct FuseHold<G> {
    _guard: Option<G>,
    name: String,
    /// Whether this is a shared hold taken by [`fuse_shared`] that took the lock (not a nested one).
    shared_outer: bool,
}

thread_local! {
    /// Whether this thread holds [`FUSE_TESTS`] shared now (see [`fuse_shared`]).
    static HOLDS_SHARED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl<G> Drop for FuseHold<G> {
    fn drop(&mut self) {
        if self._guard.is_none() {
            // A nested shared hold: the outer one is still listed and still holds the lock.
            return;
        }
        if self.shared_outer {
            HOLDS_SHARED.with(|h| h.set(false));
        }
        let mut h = FUSE_HOLDERS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = h.iter().position(|(n, ..)| *n == self.name) {
            h.remove(i);
        }
    }
}

/// Takes [`FUSE_TESTS`] with `try`, polling, and fails with the name of the lock, of this test and
/// of the tests that hold it when [`FUSE_LOCK_LIMIT`] passes.
fn fuse_take<G>(how: &'static str, mut attempt: impl FnMut() -> Option<G>) -> FuseHold<G> {
    watch_hold_limit();
    let name = thread_name();
    let start = Instant::now();
    let guard = loop {
        if let Some(g) = attempt() {
            break g;
        }
        if start.elapsed() > FUSE_LOCK_LIMIT * time_scale() {
            let held = FUSE_HOLDERS.lock().unwrap_or_else(|e| e.into_inner());
            let held: Vec<String> = held.iter().map(|(n, h, _)| format!("{n} ({h})")).collect();
            panic!(
                "{name}: waited {} s for the FUSE_TESTS lock ({how}); held by: {}",
                start.elapsed().as_secs(),
                if held.is_empty() {
                    "nobody listed (a writer is queued)".to_owned()
                } else {
                    held.join(", ")
                }
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    FUSE_HOLDERS.lock().unwrap_or_else(|e| e.into_inner()).push((name.clone(), how, Instant::now()));
    FuseHold { _guard: Some(guard), name, shared_outer: false }
}

/// The tests waiting for the exclusive hold: new shared holds wait for them, as the blocking
/// lock does, so that polling does not starve a writer while readers keep overlapping.
static WRITERS_WAITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The shared hold of [`FUSE_TESTS`], taken by [`skip_without_fuse!`] for the whole test.
///
/// A thread that holds it shared already (a test that has `skip_without_fuse!` and `spawns_children!`) takes
/// no second hold: with a writer waiting, new shared holds wait for it, so a second read lock of the same
/// thread waits for a writer that waits for the first one, until the writer's limit fails it (candidate-gate
/// runs 19157, 20471, 22196: `pcm_filter_option` held the lock for 10 to 30 min, then two exclusive tests failed).
pub fn fuse_shared() -> FuseHold<std::sync::RwLockReadGuard<'static, ()>> {
    use std::sync::atomic::Ordering::SeqCst;
    if HOLDS_SHARED.with(|h| h.get()) {
        return FuseHold { _guard: None, name: thread_name(), shared_outer: false };
    }
    let mut hold = fuse_take("shared", || match FUSE_TESTS.try_read() {
        _ if WRITERS_WAITING.load(SeqCst) > 0 => None,
        Ok(g) => Some(g),
        Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    });
    HOLDS_SHARED.with(|h| h.set(true));
    hold.shared_outer = true;
    hold
}

/// The exclusive hold of [`FUSE_TESTS`], for a test that stops a daemon.
pub fn fuse_exclusive() -> FuseHold<std::sync::RwLockWriteGuard<'static, ()>> {
    use std::sync::atomic::Ordering::SeqCst;
    assert!(
        !HOLDS_SHARED.with(|h| h.get()),
        "{}: exclusive FUSE_TESTS hold while holding it shared: a deadlock",
        thread_name()
    );
    /// Counts this test as waiting, until it has the lock or fails.
    struct Waiting;
    impl Drop for Waiting {
        fn drop(&mut self) {
            WRITERS_WAITING.fetch_sub(1, SeqCst);
        }
    }
    WRITERS_WAITING.fetch_add(1, SeqCst);
    let _waiting = Waiting;
    fuse_take("exclusive", || match FUSE_TESTS.try_write() {
        Ok(g) => Some(g),
        Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    })
}

/// Holds [`FUSE_TESTS`] shared until the enclosing test ends, for a test that spawns processes
/// without needing FUSE (#335). Without it, such a test forked while a FUSE test read a file
/// on a mount whose daemon it then stopped: the child inherited the descriptor, blocked in
/// `exec` closing it, and kept the mount busy, so that the stopping test failed to unmount it.
macro_rules! spawns_children {
    () => {
        let _fuse_tests = $crate::common::fuse_shared();
    };
}
/// Skips the enclosing test if FUSE is missing, or fails it under `SACDFS_FUSE_TESTS=1`; else
/// holds [`FUSE_TESTS`] until the test ends, shared, or exclusive for `skip_without_fuse!(exclusive)`,
/// under a time limit, with the mount reaper armed ([`arm_mount_reaper`]).
macro_rules! skip_without_fuse {
    () => {
        if !$crate::common::fuse_available() {
            $crate::common::skip!($crate::common::NO_FUSE);
        }
        $crate::common::arm_mount_reaper();
        let _fuse_tests = $crate::common::fuse_shared();
    };
    (exclusive) => {
        if !$crate::common::fuse_available() {
            $crate::common::skip!($crate::common::NO_FUSE);
        }
        $crate::common::arm_mount_reaper();
        let _fuse_tests = $crate::common::fuse_exclusive();
    };
}

/// The reasons of the partial skips: the part of a test that needs a tool which is not installed.
pub const NO_GETFATTR: &str = "no getfattr: install attr (the getfattr checks did not run)";
pub const NO_FFPROBE: &str = "no ffprobe: install ffmpeg (the ffprobe check did not run)";

/// The reason the tests of a stuck mount give when they skip.
pub const NO_FUSE_ABORT: &str = "cannot abort a FUSE connection: /sys/fs/fuse/connections is not writable";

/// The reason the real-disc tests give when they skip.
pub const NO_REAL_IMAGES: &str = "needs real disc images: set SACDFS_REAL_IMAGES";

/// The `.iso` images (any case, searched recursively, links to files followed) in the directory
/// `SACDFS_REAL_IMAGES` names, sorted; `None` if it isn't set, so the test skips. A real-disc run
/// must not pass for having looked at nothing (#220): `SACDFS_REAL_TESTS=1`, as
/// `scripts/real-discs.sh` sets, makes an unset variable fail instead of skip, and a directory
/// that is missing or holds no image fails in any case.
pub fn real_images() -> Option<(PathBuf, Vec<PathBuf>)> {
    let Some(dir) = std::env::var_os("SACDFS_REAL_IMAGES") else {
        assert!(
            !std::env::var_os("SACDFS_REAL_TESTS").is_some_and(|v| v == "1"),
            "SACDFS_REAL_TESTS=1 but SACDFS_REAL_IMAGES is not set"
        );
        return None;
    };
    let dir = PathBuf::from(dir);
    assert!(dir.is_dir(), "SACDFS_REAL_IMAGES is not a directory");
    let mut images = Vec::new();
    let mut stack = vec![dir.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() && !p.is_symlink() {
                stack.push(p);
            } else if p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("iso")) {
                images.push(p);
            }
        }
    }
    images.sort();
    assert!(!images.is_empty(), "SACDFS_REAL_IMAGES holds no .iso image");
    // The tests take the sector count from the file's size, so a truncated image agrees with
    // itself everywhere; the TOC says how far the audio runs (#294).
    for image in &images {
        if let Err(why) = check_image_complete(image) {
            panic!("image {}: {why}", image.display());
        }
    }
    Some((dir, images))
}

/// Whether the image holds everything its TOC points at: each area's TOC copies and its audio,
/// up to `audio_end_lsn`, lie within the file. A truncated image (a partial copy or download)
/// fails; the real-disc tests alone would pass it, as the sector count comes from its size (#294).
pub fn check_image_complete(path: &Path) -> Result<(), String> {
    let disc = sacdfs::disc::Disc::open_with(path, 1, sacdfs::disc::Tuning::default(), None)
        .map_err(|e| format!("does not open as an SACD image: {e}"))?;
    let toc = disc.toc();
    // An area whose TOC copies lie past the end is dropped when the image opens, so the areas
    // that remain can all look whole: the master TOC's pointers say which were meant to be there.
    for slot in scarletbook::Slot::ALL {
        let p = toc.master.pointer(slot);
        if p.is_used() {
            let end = u64::from(p.toc1_lsn.max(p.toc2_lsn)) + u64::from(p.toc_sectors);
            if end > toc.sectors {
                return Err(format!(
                    "truncated: area TOC of slot {slot} ends at sector {end}, the file holds {}",
                    toc.sectors
                ));
            }
        }
    }
    for (i, a) in toc.areas.iter().enumerate() {
        let toc_end = u64::from(a.toc_lsn) + u64::from(a.toc_sectors);
        let audio_end = u64::from(a.audio_end_lsn) + 1;
        if toc_end > toc.sectors || audio_end > toc.sectors {
            return Err(format!(
                "truncated: area {i} needs {} sectors, the file holds {}",
                toc_end.max(audio_end),
                toc.sectors
            ));
        }
    }
    Ok(())
}

/// Fails unless every image in `images` is the source of at least one of `served` (the disc paths
/// of a tree's files). The tree drops an image that doesn't open without a word, so a run over a
/// directory of broken images would otherwise check less than it says. The directory must hold
/// SACD images only.
pub fn assert_every_image_served(images: &[PathBuf], served: impl IntoIterator<Item = PathBuf>) {
    let served: std::collections::BTreeSet<PathBuf> = served.into_iter().collect();
    let missing = images.iter().filter(|i| !served.contains(*i)).count();
    assert!(missing == 0, "{missing} of {} images served no file", images.len());
}

/// Skips the enclosing test unless `SACDFS_REAL_IMAGES` names a directory of images; gives
/// that directory and its images.
macro_rules! real_images_or_skip {
    () => {
        match $crate::common::real_images() {
            Some(found) => found,
            None => $crate::common::skip!($crate::common::NO_REAL_IMAGES),
        }
    };
}

#[allow(unused_imports)] // not every test file uses each of them
pub(crate) use {real_images_or_skip, skip, skip_without_fuse, spawns_children, test_name};

/// Runs `cmd` to its end, for up to 30 s (times the time scale): `None` after that, with the
/// process killed. A bare `status()` has no limit, and a `fusermount3` or `kill` that does not
/// return held a test, and the FUSE lock with it, until the job's limit (#602).
pub fn status_within(cmd: &mut Command) -> Option<std::process::ExitStatus> {
    let mut child = cmd.spawn().ok()?;
    let start = Instant::now();
    loop {
        if let Some(st) = child.try_wait().ok().flatten() {
            return Some(st);
        }
        if start.elapsed() > Duration::from_secs(30) * time_scale() {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// [`status_within`] of `fusermount3` with `args`, for a test: fails naming the command if it hangs.
pub fn fusermount(args: &[&str], mountpoint: &Path) -> std::process::ExitStatus {
    status_within(Command::new("fusermount3").args(args).arg(mountpoint).stderr(Stdio::null()))
        .unwrap_or_else(|| panic!("fusermount3 {args:?} {} did not return", mountpoint.display()))
}

/// Waits for `child` to exit, for up to 30 s (times the time scale), and returns its status;
/// kills it and fails naming `what` after that.
pub fn wait_within(child: &mut std::process::Child, what: &str) -> std::process::ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(st) = child.try_wait().unwrap() {
            return st;
        }
        if start.elapsed() > Duration::from_secs(30) * time_scale() {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{what} did not exit");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Unmounts the FUSE mount at `mountpoint` with `fusermount3 -u`, retrying for up to
/// 20 s. Right after files on the mount are closed, the kernel can hold it busy for a
/// moment and `fusermount3` fails with EBUSY (#41); `tests/export.rs` retries the same way.
pub fn unmount_retrying(mountpoint: &Path) {
    let start = Instant::now();
    loop {
        let st = fusermount(&["-u"], mountpoint);
        if st.success() {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "the mount stays busy");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether a FUSE file system is mounted at `mountpoint`.
pub fn is_mounted(mountpoint: &Path) -> bool {
    let info = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let mp = mountpoint.to_str().unwrap();
    // Field 5 is the mount point; after " - " come the type ("fuse" or "fuse.sacdfs",
    // depending on how it was mounted) and the source.
    info.lines().any(|l| {
        l.split(' ').nth(4) == Some(mp) && l.split(" - ").nth(1).is_some_and(|t| t.starts_with("fuse"))
    })
}

/// Lets the clock of the filesystem under the source pass one tick of its time stamps (up to a
/// second on some filesystems): the tree notices a change in a folder by its modification time,
/// so a change made in the same tick as the folder's last scan would never be seen.
pub fn settle_mtime() {
    std::thread::sleep(Duration::from_millis(1100));
}

/// Waits for `cond`, looking every 20 ms, and fails the test after 30 s (times the time scale) with `what`.
pub fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < Duration::from_secs(30) * time_scale(), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A reply of the core's API ([`sacdfs::vfs::Volume`]) that hands its answer to the test, as a
/// front end that must answer before its callback returns would wait for it.
pub struct To<T>(Sender<Result<T, Error>>);

impl<T: Send + 'static> Fail for To<T> {
    fn fail(self, err: Error) {
        let _ = self.0.send(Err(err));
    }
}

impl<T: Send + 'static> Reply<T> for To<T> {
    fn reply(self, r: Result<T, Error>) {
        let _ = self.0.send(r);
    }
}

impl DataReply for To<Vec<u8>> {
    fn data(self, data: &[u8]) {
        let _ = self.0.send(Ok(data.to_vec()));
    }
}

/// The answer to the request `f` makes with a [`To`], waited for up to 60 s.
pub fn ask<T: Send + 'static>(f: impl FnOnce(To<T>)) -> Result<T, Error> {
    let (tx, rx) = mpsc::channel::<Result<T, Error>>();
    f(To(tx));
    rx.recv_timeout(Duration::from_secs(60)).expect("no answer")
}

/// The corpus directory.
pub fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

/// The manifest's cases.
pub fn cases() -> Vec<Value> {
    let text = std::fs::read_to_string(corpus().join("manifest.json")).unwrap();
    let m: Value = serde_json::from_str(&text).unwrap();
    m["cases"].as_array().unwrap().clone()
}

/// The image of a case.
pub fn image(case: &Value) -> PathBuf {
    corpus().join("images").join(format!("{}.iso", case["id"].as_str().unwrap()))
}

/// The directory name of a slot.
pub fn area_dir(slot: &str) -> &'static str {
    match slot {
        "2ch" => "Stereo",
        "multichannel" => "Multichannel",
        s => panic!("unknown slot {s}"),
    }
}

/// The track number a file name starts with.
pub fn track_number(name: &str) -> u32 {
    name.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// Checks a whole DSF file's structure and returns each channel's audio as the corpus
/// hashes it: DSD bytes, earliest sample in the MSB, padding removed.
pub fn dsf_channels(file: &[u8]) -> Vec<Vec<u8>> {
    assert_eq!(&file[0..4], b"DSD ");
    assert_eq!(u64_at(file, 4), 28);
    assert_eq!(u64_at(file, 12), file.len() as u64, "total size");
    assert_eq!(&file[28..32], b"fmt ");
    let channels = u32_at(file, 52) as usize;
    assert_eq!(u32_at(file, 60), 1, "bits per sample");
    let samples = u64_at(file, 64);
    let block = u32_at(file, 72) as usize;
    assert_eq!(block, 4096);
    assert_eq!(&file[80..84], b"data");
    let data_len = (u64_at(file, 84) - 12) as usize;
    let data = &file[92..92 + data_len];
    let metadata = u64_at(file, 20) as usize;
    if metadata != 0 {
        assert_eq!(metadata, 92 + data_len);
        assert_eq!(&file[metadata..metadata + 3], b"ID3");
    } else {
        assert_eq!(file.len(), 92 + data_len);
    }
    let per = (samples / 8) as usize;
    assert_eq!(data_len, per.div_ceil(block) * block * channels);
    let mut out = vec![Vec::with_capacity(per); channels];
    for group in data.chunks(block * channels) {
        for (c, b) in group.chunks(block).enumerate() {
            out[c].extend_from_slice(b);
        }
    }
    for ch in &mut out {
        assert!(ch[per..].iter().all(|&b| b == 0), "padding is zero");
        ch.truncate(per);
        for b in ch.iter_mut() {
            *b = b.reverse_bits();
        }
    }
    out
}

/// Lower-case hex SHA-256.
pub fn sha256(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// A parsed WAV file.
#[derive(Debug)]
pub struct Wav {
    pub rf64: bool,
    pub channels: u16,
    pub rate: u32,
    pub bits: u16,
    pub mask: u32,
    /// The data chunk body.
    pub data: std::ops::Range<usize>,
    /// Samples per channel (from ds64 for RF64, else from the data length).
    pub samples: u64,
    /// The `LIST`/`INFO` fields.
    pub info: Vec<(String, String)>,
    /// The body of the `id3 ` chunk.
    pub id3: Option<Vec<u8>>,
    /// Chunk ids in file order.
    pub chunks: Vec<String>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}

/// Decodes Windows-1252, the encoding of WAV `INFO` text (#444); panics on the five bytes it
/// leaves undefined.
pub fn from_cp1252(bytes: &[u8]) -> String {
    const HIGH: &str = "\u{20AC}?\u{201A}\u{0192}\u{201E}\u{2026}\u{2020}\u{2021}\u{02C6}\u{2030}\u{0160}\u{2039}\u{0152}?\u{017D}??\u{2018}\u{2019}\u{201C}\u{201D}\u{2022}\u{2013}\u{2014}\u{02DC}\u{2122}\u{0161}\u{203A}\u{0153}?\u{017E}\u{0178}";
    let high: Vec<char> = HIGH.chars().collect();
    assert_eq!(high.len(), 32);
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => {
                let c = high[usize::from(b - 0x80)];
                assert_ne!(c, '?', "byte {b:#x} is undefined in Windows-1252");
                c
            }
            b => char::from(b),
        })
        .collect()
}

/// Parses and checks a whole WAV file: RIFF or RF64, `WAVE_FORMAT_EXTENSIBLE` 24-bit PCM,
/// sizes that add up exactly to the file length.
pub fn parse_wav(file: &[u8]) -> Wav {
    let rf64 = match &file[0..4] {
        b"RIFF" => false,
        b"RF64" => true,
        other => panic!("not a WAV file: {other:?}"),
    };
    assert_eq!(&file[8..12], b"WAVE");
    let mut riff_size = u64::from(u32_at(file, 4));
    let mut data_size64 = None;
    let mut samples64 = None;
    let mut at = 12;
    let mut w = Wav {
        rf64,
        channels: 0,
        rate: 0,
        bits: 0,
        mask: 0,
        data: 0..0,
        samples: 0,
        info: Vec::new(),
        id3: None,
        chunks: Vec::new(),
    };
    while at < file.len() {
        let id = std::str::from_utf8(&file[at..at + 4]).unwrap().to_owned();
        let mut size = u64::from(u32_at(file, at + 4));
        let body = at + 8;
        if id == "data" && rf64 {
            assert_eq!(size, u64::from(u32::MAX));
            size = data_size64.unwrap();
        }
        let end = body + size as usize;
        assert!(end <= file.len(), "chunk {id} runs past the end");
        match id.as_str() {
            "ds64" => {
                assert!(rf64 && w.chunks.is_empty(), "ds64 first, in RF64 only");
                assert_eq!(u32_at(file, 4), u32::MAX);
                riff_size = u64_at(file, body);
                data_size64 = Some(u64_at(file, body + 8));
                samples64 = Some(u64_at(file, body + 16));
            }
            "fmt " => {
                assert_eq!(size, 40);
                assert_eq!(u16_at(file, body), 0xFFFE, "WAVE_FORMAT_EXTENSIBLE");
                w.channels = u16_at(file, body + 2);
                w.rate = u32_at(file, body + 4);
                let align = u16_at(file, body + 12);
                w.bits = u16_at(file, body + 14);
                assert_eq!(align, w.channels * w.bits / 8);
                assert_eq!(u32_at(file, body + 8), w.rate * u32::from(align));
                assert_eq!(u16_at(file, body + 16), 22);
                assert_eq!(u16_at(file, body + 18), w.bits, "valid bits");
                w.mask = u32_at(file, body + 20);
                assert_eq!(
                    &file[body + 24..body + 40],
                    &[0x01, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71],
                    "PCM subformat"
                );
            }
            "data" => {
                w.data = body..end;
                let align = u64::from(w.channels) * 3;
                assert_eq!(size % align, 0);
                w.samples = samples64.unwrap_or(size / align);
                assert_eq!(w.samples, size / align);
            }
            "LIST" => {
                assert_eq!(&file[body..body + 4], b"INFO");
                let mut p = body + 4;
                while p < end {
                    let fid = std::str::from_utf8(&file[p..p + 4]).unwrap().to_owned();
                    let n = u32_at(file, p + 4) as usize;
                    let text = &file[p + 8..p + 8 + n];
                    assert_eq!(text.last(), Some(&0), "INFO strings end in NUL");
                    w.info.push((fid, from_cp1252(&text[..n - 1])));
                    p += 8 + n + n % 2;
                }
                assert_eq!(p, end);
            }
            "id3 " => w.id3 = Some(file[body..end].to_vec()),
            "JUNK" => assert!(file[body..end].iter().all(|&b| b == 0), "JUNK is zeros"),
            other => panic!("unexpected chunk {other:?}"),
        }
        w.chunks.push(id);
        at = end + (size as usize % 2);
    }
    assert_eq!(at, file.len());
    assert_eq!(riff_size, file.len() as u64 - 8, "RIFF size");
    assert_eq!(w.bits, 24);
    w
}

/// `path` with `/` between its parts on every system, as the tests compare it.
pub fn slash(path: &Path) -> String {
    path.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// Writes all of `buf` at `offset` of `file`, on every system.
pub fn write_all_at(file: &std::fs::File, buf: &[u8], offset: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::write_all_at(file, buf, offset)
    }
    #[cfg(not(unix))]
    {
        use std::io::Seek;
        let mut f = file;
        f.seek(std::io::SeekFrom::Start(offset))?;
        f.write_all(buf)
    }
}

/// Puts image `src` at `dst` for a test's SOURCE: a symbolic link on Unix, a copy elsewhere
/// (a link on Windows needs a privilege).
pub fn link(src: impl AsRef<Path>, dst: impl AsRef<Path>) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(src, dst)
    }
    #[cfg(not(unix))]
    {
        std::fs::copy(src, dst).map(drop)
    }
}

/// Stops a spawned `sacdfs` with SIGTERM and waits (up to 10 s) for it to exit, killing it
/// only as a last resort. A SIGKILL while the process is writing its coverage profile at exit
/// leaves a truncated `.profraw` and fails the coverage job (#127).
pub fn stop_gracefully(child: &mut std::process::Child) {
    let _ = Command::new("kill").arg("-TERM").arg(child.id().to_string()).status();
    let start = Instant::now();
    while child.try_wait().ok().flatten().is_none() {
        if start.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Tracks that sacdfs lists differently from the manifest, on purpose: tracks whose frames
/// overlap are listed so that no two share a frame (`sacdfs::track_ranges`; docs/design.md,
/// "Track sizes"). Per case, slot and track number: `None` when the track is not shown (it
/// starts where an earlier track starts), or its first and end frame with the case and track
/// of the manifest that has exactly those frames, whose audio hashes it must match.
#[allow(clippy::type_complexity)]
pub const DEPARTURES: &[(&str, &str, u32, Option<(u64, u64, &str, u32)>)] = &[
    // Three tracks over the whole area: the first is kept, the others lie inside it.
    ("track-starts-overlap", "2ch", 2, None),
    ("track-starts-overlap", "2ch", 3, None),
    // Every duration clamped to the play time: each track ends where the next one starts.
    ("track-duration-max", "2ch", 1, Some((0, 4, "track-lsn-reversed", 1))),
    ("track-duration-max", "2ch", 2, Some((4, 8, "track-lsn-reversed", 2))),
];

/// Tracks that the library lists only through its recovery of a damaged table of contents (scarletbook
/// 1.5.0, #975), which the manifest, made for a reader that does not recover, leaves out: case, area
/// slot, track number, and the case of the manifest whose same track has exactly the same audio (the
/// case's stereo area, whose table has no valid first copy, is the one of `hostile-base`).
pub const RECOVERIES: &[(&str, &str, u32, &str)] = &[
    ("master-toc1-garbage-toc2-ok", "2ch", 1, "hostile-base"),
    ("master-toc1-garbage-toc2-ok", "2ch", 2, "hostile-base"),
    ("master-toc1-garbage-toc2-ok", "2ch", 3, "hostile-base"),
];

/// The manifest's expected audio of track `n` of `slot` in case `id`.
fn reference_track(id: &str, slot: &str, n: u32) -> Value {
    let case = cases().into_iter().find(|c| c["id"] == id).unwrap();
    let area = case["expected"]["audio"].as_array().unwrap().iter().find(|a| a["area"] == slot).unwrap();
    area["tracks"].as_array().unwrap().iter().find(|t| t["number"] == n).unwrap().clone()
}

/// The tracks sacdfs lists for a case, by area directory and number, with the manifest's
/// expected audio: the manifest's "ok" tracks, with the [`DEPARTURES`] applied.
pub fn listed_tracks(case: &Value) -> std::collections::BTreeMap<(String, u32), Value> {
    let id = case["id"].as_str().unwrap();
    let mut want = std::collections::BTreeMap::new();
    for area in case["expected"]["audio"].as_array().unwrap() {
        let dir = area_dir(area["area"].as_str().unwrap()).to_owned();
        for t in area["tracks"].as_array().unwrap() {
            if t["outcome"] == "ok" {
                want.insert((dir.clone(), t["number"].as_u64().unwrap() as u32), t.clone());
            }
        }
    }
    for &(case_id, slot, n, listed) in DEPARTURES {
        if case_id != id {
            continue;
        }
        let key = (area_dir(slot).to_owned(), n);
        match listed {
            None => {
                assert!(
                    want.remove(&key).is_some(),
                    "{id}: departure for a track the manifest does not show"
                );
            }
            Some((first, end, same_case, same_n)) => {
                let mut t = reference_track(same_case, slot, same_n);
                assert_eq!((t["first_frame"].as_u64(), t["end_frame"].as_u64()), (Some(first), Some(end)));
                t["number"] = n.into();
                assert!(
                    want.insert(key, t).is_some(),
                    "{id}: departure for a track the manifest does not show"
                );
            }
        }
    }
    for &(case_id, slot, n, same_case) in RECOVERIES {
        if case_id == id {
            let key = (area_dir(slot).to_owned(), n);
            assert!(
                want.insert(key, reference_track(same_case, slot, n)).is_none(),
                "{id}: recovered a track the manifest shows"
            );
        }
    }
    want
}

/// Whether `tool` is a file in a folder of `PATH`. Looked up, not started: under valgrind a
/// program that does not exist starts "successfully" (the failed exec is not reported back to
/// the caller, the child just exits with 127), so a test that asked by starting the tool went on
/// to use a tool that is not there.
pub fn have_tool(tool: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(tool).is_file()))
}

/// How many times longer the time limits of the tests are: 1, or `SACDFS_TEST_TIME_SCALE`
/// (`scripts/leak-check.sh` sets it). Under valgrind sacdfs runs some 30 times slower: a healthy
/// request does not finish within a 2 s request timeout, and a start-up does not take 2 s.
pub fn time_scale() -> u32 {
    std::env::var("SACDFS_TEST_TIME_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1)
}
