// SPDX-License-Identifier: GPL-3.0-or-later

//! An area that a read error took from a disc (#975, scarletbook 1.5.0): the disc is not shown as the whole
//! disc. A lasting error ends in the retry that is already there (tried again after waits, then left
//! out until the file changes), an error that ends brings the whole disc, and a file that is too short
//! for an area's table, with no read error, is shown at once without that area and with a warning.
//!
//! The mount tests need `/dev/fuse` and `fusermount3`. A test binary of its own: it installs the
//! process's logger.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ffi::OsStr;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use fuser::{
    Config, Errno, FileAttr, FileHandle, FileType, Filesystem, FopenFlags, Generation, INodeNo, LockOwner,
    MountOption, OpenFlags, ReplyAttr, ReplyData, ReplyEntry, ReplyOpen, Request, Session,
};

use common::corpus;
use sacdfs::disc::Tuning;
use sacdfs::sidecar::Sidecars;
use sacdfs::tree::{Output, SourceDir, Tree};

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record<'_>) {
        if self.enabled(r.metadata()) {
            LINES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(format!("{}", r.args()));
        }
    }
    fn flush(&self) {}
}

static CAPTURE: Capture = Capture;

/// A copy of the captured lines (a failed assertion that formats them must not poison the logger).
fn all_lines() -> Vec<String> {
    LINES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

/// The captured lines that contain `text` and `scope` (a test's own temporary folder: the tests of this file
/// run as threads of one process and share the log).
fn lines_in(scope: &Path, text: &str) -> Vec<String> {
    let scope = scope.to_string_lossy();
    all_lines().iter().filter(|l| l.contains(text) && l.contains(scope.as_ref())).cloned().collect()
}

const IMAGE: &str = "images/dsd-stereo-mch-2048.iso";
const SECTOR: u64 = 2048;

/// One image file, served by an in-process FUSE file system: reads that touch `faults` fail with `errno`
/// (`EIO` unless a test says otherwise) until `cleared` is set.
struct FaultFs {
    data: Vec<u8>,
    faults: Vec<Range<u64>>,
    cleared: Arc<AtomicBool>,
    opens: Arc<AtomicUsize>,
    errno: Errno,
}

const FILE: INodeNo = INodeNo(2);

fn attr(ino: INodeNo, size: u64) -> FileAttr {
    let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let dir = ino == INodeNo::ROOT;
    FileAttr {
        ino,
        size: if dir { 0 } else { size },
        blocks: 0,
        atime: t,
        mtime: t,
        ctime: t,
        crtime: t,
        kind: if dir { FileType::Directory } else { FileType::RegularFile },
        perm: if dir { 0o555 } else { 0o444 },
        nlink: if dir { 2 } else { 1 },
        uid: 0,
        gid: 0,
        rdev: 0,
        blksize: 4096,
        flags: 0,
    }
}

impl Filesystem for FaultFs {
    fn lookup(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEntry) {
        if parent == INodeNo::ROOT && name == "bad.iso" {
            reply.entry(&Duration::ZERO, &attr(FILE, self.data.len() as u64), Generation(0));
        } else {
            reply.error(Errno::ENOENT);
        }
    }

    fn getattr(&self, _req: &Request, ino: INodeNo, _fh: Option<FileHandle>, reply: ReplyAttr) {
        reply.attr(&Duration::ZERO, &attr(ino, self.data.len() as u64));
    }

    fn open(&self, _req: &Request, _ino: INodeNo, _flags: OpenFlags, _kill_suid_gid: bool, reply: ReplyOpen) {
        self.opens.fetch_add(1, Ordering::SeqCst);
        reply.opened(FileHandle(0), FopenFlags::FOPEN_DIRECT_IO);
    }

    fn read(
        &self,
        _req: &Request,
        _ino: INodeNo,
        _fh: FileHandle,
        offset: u64,
        size: u32,
        _flags: OpenFlags,
        _lock_owner: Option<LockOwner>,
        reply: ReplyData,
    ) {
        let end = offset + u64::from(size);
        if !self.cleared.load(Ordering::SeqCst) && self.faults.iter().any(|f| offset < f.end && f.start < end)
        {
            reply.error(self.errno);
            return;
        }
        let at = usize::try_from(offset).unwrap().min(self.data.len());
        let to = usize::try_from(end).unwrap().min(self.data.len());
        reply.data(&self.data[at..to]);
    }
}

/// The two tables of the multichannel area of [`IMAGE`], as byte ranges.
fn multichannel_tables(data: &[u8]) -> Vec<Range<u64>> {
    // The corpus image's pointer: toc1_lsn 594, toc2_lsn 656, 6 sectors (checked against the library).
    let path = corpus().join(IMAGE);
    let disc = sacdfs::disc::Disc::open(&path, 0, Tuning::default()).unwrap();
    let p = disc.toc().master.pointer(scarletbook::Slot::Multichannel);
    assert!(p.is_used() && data.len() as u64 > u64::from(p.toc2_lsn) * SECTOR);
    let n = u64::from(p.toc_sectors) * SECTOR;
    vec![
        u64::from(p.toc1_lsn) * SECTOR..u64::from(p.toc1_lsn) * SECTOR + n,
        u64::from(p.toc2_lsn) * SECTOR..u64::from(p.toc2_lsn) * SECTOR + n,
    ]
}

struct Setup {
    base: tempfile::TempDir,
    tree: Tree,
    cleared: Arc<AtomicBool>,
    opens: Arc<AtomicUsize>,
    _session: fuser::BackgroundSession,
}

/// A folder `Album` holding the corpus image `bad.iso`, served with read errors on the multichannel
/// area's two tables.
fn setup() -> Setup {
    setup_with(multichannel_tables, Errno::EIO)
}

/// The three copies of the master table of contents of [`IMAGE`], as byte ranges.
fn master_copies(_data: &[u8]) -> Vec<Range<u64>> {
    (0..3).map(|c| (510 + 10 * c) * SECTOR..(520 + 10 * c) * SECTOR).collect()
}

/// [`setup`] with the ranges that `faults` gives for the image's bytes, failing with `errno`.
fn setup_with(faults: impl Fn(&[u8]) -> Vec<Range<u64>>, errno: Errno) -> Setup {
    let base = tempfile::tempdir().unwrap();
    let (src, mnt) = (base.path().join("src"), base.path().join("mnt"));
    std::fs::create_dir_all(src.join("Album")).unwrap();
    std::fs::create_dir_all(&mnt).unwrap();
    let data = std::fs::read(corpus().join(IMAGE)).unwrap();
    let faults = faults(&data);
    let (cleared, opens) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
    let fs = FaultFs { data, faults, cleared: cleared.clone(), opens: opens.clone(), errno };
    let mut config = Config::default();
    config.mount_options = vec![MountOption::RO, MountOption::FSName("sacdfs-fault-test".to_owned())];
    let session = Session::new(fs, &mnt, &config).unwrap().spawn().unwrap();
    let start = Instant::now();
    while !mnt.join("bad.iso").is_file() {
        assert!(start.elapsed() < Duration::from_secs(30), "timed out waiting for the mount");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::os::unix::fs::symlink(mnt.join("bad.iso"), src.join("Album/bad.iso")).unwrap();
    let tree = Tree::with_options(
        SourceDir::scan_with(&src, &Sidecars::standard(), None).unwrap(),
        Tuning::default(),
        Output::default(),
    );
    Setup { base, tree, cleared, opens, _session: session }
}

/// The names below `Album/bad`, if the image is listed.
fn areas_of(tree: &Tree) -> Option<Vec<String>> {
    let album = tree.resolve(Path::new("Album")).unwrap();
    let listed = tree.children(album).unwrap();
    let bad = listed.iter().find(|e| e.name.to_string_lossy() == "bad")?.ino;
    let mut v: Vec<String> =
        tree.children(bad).unwrap().iter().map(|e| e.name.to_string_lossy().into_owned()).collect();
    v.sort();
    Some(v)
}

/// A read error that lasts: both tables of the multichannel area fail. The disc is not shown (not
/// without that area), tried again after waits, and after `EIO_TRIES` opens left out until the file
/// changes; the log names the area and the cause.
#[test]
fn a_lasting_read_error_in_an_area_table_hides_the_disc_and_the_log_names_the_cause() {
    common::skip_without_fuse!();
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Info);
    let s = setup();
    let tries = sacdfs::tree::EIO_TRIES as usize;
    let scanned = s.opens.load(Ordering::SeqCst);
    let start = Instant::now();
    while s.opens.load(Ordering::SeqCst) < scanned + tries {
        assert!(start.elapsed() < Duration::from_secs(20), "not tried again after the wait");
        assert_eq!(areas_of(&s.tree), None, "shown without an area while the error lasts");
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(areas_of(&s.tree), None);
    assert!(
        !lines_in(s.base.path(), "the table of the multichannel area could not be read").is_empty(),
        "{:?}",
        all_lines()
    );
    let last = lines_in(s.base.path(), "not tried again until it changes");
    // The number, not the words: musl's text for it is "I/O error", glibc's "Input/output error".
    assert!(!last.is_empty() && last[0].contains("(os error 5)"), "{last:?}");
}

/// A read error that ends: the next try shows the whole disc, both areas.
#[test]
fn a_read_error_that_ends_brings_the_whole_disc_at_the_next_try() {
    common::skip_without_fuse!();
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Info);
    let s = setup();
    assert_eq!(areas_of(&s.tree), None, "shown without an area while the error lasts");
    s.cleared.store(true, Ordering::SeqCst);
    let start = Instant::now();
    loop {
        if let Some(v) = areas_of(&s.tree) {
            assert_eq!(v, ["Multichannel", "Stereo"]);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "not shown after the error ended");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// A file too short for the table of the multichannel area, with no read error: shown at once with its
/// stereo area, and one warning names the missing one.
#[test]
fn a_file_too_short_for_an_area_table_is_shown_at_once_with_a_warning() {
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Info);
    let base = tempfile::tempdir().unwrap();
    let src = base.path().join("src");
    std::fs::create_dir_all(src.join("Album")).unwrap();
    let data = std::fs::read(corpus().join(IMAGE)).unwrap();
    let cut = multichannel_tables(&data)[0].start;
    std::fs::write(src.join("Album/short.iso"), &data[..usize::try_from(cut).unwrap()]).unwrap();
    let tree = Tree::with_options(
        SourceDir::scan_with(&src, &Sidecars::standard(), None).unwrap(),
        Tuning::default(),
        Output::default(),
    );
    let album = tree.resolve(Path::new("Album")).unwrap();
    let short =
        tree.children(album).unwrap().iter().find(|e| e.name.to_string_lossy() == "short").unwrap().ino;
    let names: Vec<String> =
        tree.children(short).unwrap().iter().map(|e| e.name.to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["Stereo"]);
    let warned = lines_in(base.path(), "the disc is shown without that area");
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains("multichannel") && warned[0].contains("short.iso"), "{warned:?}");
}

/// A lasting `EIO` on all three copies of the master table of contents: the library refuses the image with
/// the error as its source, and the image is tried `EIO_TRIES` times and then left out until its file
/// changes, like any image on a failing disk. Needs scarletbook 1.5.0: it is the code that wraps the error.
#[test]
fn a_lasting_read_error_in_all_master_copies_is_given_up_after_the_tries() {
    common::skip_without_fuse!();
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Info);
    let s = setup_with(master_copies, Errno::EIO);
    let tries = sacdfs::tree::EIO_TRIES as usize;
    let start = Instant::now();
    while lines_in(s.base.path(), "not tried again until it changes").is_empty() {
        assert!(start.elapsed() < Duration::from_secs(30), "never given up: {:?}", all_lines());
        assert_eq!(areas_of(&s.tree), None);
        std::thread::sleep(Duration::from_millis(100));
    }
    // The last try may still be closing its files when its line is logged: look from a quiet moment on.
    std::thread::sleep(Duration::from_millis(1500));
    let opens = s.opens.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(areas_of(&s.tree), None);
    assert_eq!(s.opens.load(Ordering::SeqCst), opens, "opened again after it was given up");
    assert!(opens <= tries * 2 + 2, "{opens} opens for {tries} tries");
}

/// An error that is not a passing one (a share that went away for good: `ESTALE`) on both tables of an
/// area: the disc is refused, not shown without the area, and not tried again until its file changes,
/// as 0.12.1 treated every such error.
#[test]
fn a_stale_handle_on_an_area_table_refuses_the_disc_for_good() {
    common::skip_without_fuse!();
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Info);
    let s = setup_with(multichannel_tables, Errno::ESTALE);
    assert_eq!(areas_of(&s.tree), None, "shown without an area after a read error");
    let opens = s.opens.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(areas_of(&s.tree), None);
    assert_eq!(s.opens.load(Ordering::SeqCst), opens, "opened again");
}
