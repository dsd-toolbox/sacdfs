// SPDX-License-Identifier: GPL-3.0-or-later

//! An area that a read error took from a disc (#975, #1104, scarletbook 1.5.0): the disc is not shown while
//! it is tried again. An error that ends by then brings the whole disc, one that lasts shows the disc
//! with its other area, marked and looked at again until it is whole. A file that is too short for an
//! area's table, with no read error, is shown at once without that area and with a warning.
//!
//! The mount tests need `/dev/fuse` and `fusermount3`. A test binary of its own: it installs the
//! process's logger.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ffi::OsStr;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use fuser::{
    Config, Errno, FileAttr, FileHandle, FileType, Filesystem, FopenFlags, Generation, INodeNo, LockOwner,
    MountOption, OpenFlags, ReplyAttr, ReplyData, ReplyEntry, ReplyOpen, Request, Session,
};

use common::corpus;
use sacdfs::disc::Tuning;
use sacdfs::engine::Engine;
use sacdfs::index_cache::IndexCache;
use sacdfs::sidecar::Sidecars;
use sacdfs::track::Reader;
use sacdfs::tree::{DirKind, Node, Output, SourceDir, Tree};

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
/// (`EIO` unless a test says otherwise) until `cleared` is set, and hang first while `stalled` is.
struct FaultFs {
    data: Vec<u8>,
    faults: Vec<Range<u64>>,
    cleared: Arc<AtomicBool>,
    stalled: Arc<AtomicBool>,
    opens: Arc<AtomicUsize>,
    errno: Errno,
}

const FILE: INodeNo = INodeNo(2);

/// How long the kernel may keep names and attributes: neither changes while the file system is mounted.
/// See [`settle_lseek`].
const KEEP: Duration = Duration::from_secs(24 * 3600);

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
            reply.entry(&KEEP, &attr(FILE, self.data.len() as u64), Generation(0));
        } else {
            reply.error(Errno::ENOENT);
        }
    }

    fn getattr(&self, _req: &Request, ino: INodeNo, _fh: Option<FileHandle>, reply: ReplyAttr) {
        reply.attr(&KEEP, &attr(ino, self.data.len() as u64));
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
            while self.stalled.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
            reply.error(self.errno);
            return;
        }
        let at = usize::try_from(offset).unwrap().min(self.data.len());
        let to = usize::try_from(end).unwrap().min(self.data.len());
        reply.data(&self.data[at..to]);
    }
}

/// Has the kernel learn that the file system of `file` takes no `lseek`, from a child process.
///
/// *Why:* the tree looks for holes in an image (`SEEK_HOLE`) when it lists the tracks. The kernel passes
/// that on to a FUSE file system until one such call was refused, and answers it itself from then on, from
/// the attributes it holds ([`KEEP`]). The file system here is a thread of the test, and valgrind keeps its
/// one lock during an `lseek`, also with `--sim-hints=fuse-compatible`: the thread could never answer, and
/// the test hung (#1162). A child has a lock of its own.
#[allow(unsafe_code)]
fn settle_lseek(file: &Path) {
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    let f = std::fs::File::open(file).unwrap();
    let fd = f.as_raw_fd();
    let mut child = std::process::Command::new("true");
    // SAFETY: the closure makes one system call, on a descriptor that is open until the child has run.
    unsafe {
        child.pre_exec(move || {
            libc::lseek(fd, 0, libc::SEEK_HOLE);
            Ok(())
        });
    }
    assert!(child.status().unwrap().success());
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
    /// The seek index cache and the log are the process's: one test at a time.
    _alone: MutexGuard<'static, ()>,
    base: tempfile::TempDir,
    /// The folder of the image, below the root.
    folder: PathBuf,
    tree: Tree,
    cleared: Arc<AtomicBool>,
    stalled: Arc<AtomicBool>,
    opens: Arc<AtomicUsize>,
    _session: fuser::BackgroundSession,
}

impl Drop for Setup {
    fn drop(&mut self) {
        // The file system answers again, so that it can be unmounted.
        self.stalled.store(false, Ordering::SeqCst);
    }
}

/// The seek index cache of the process.
fn seek_cache() -> &'static Arc<IndexCache> {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    let dir = DIR.get_or_init(|| tempfile::tempdir().unwrap());
    sacdfs::index_cache::install(Arc::new(IndexCache::open(dir.path()).unwrap()));
    sacdfs::index_cache::global().unwrap()
}

/// A folder `Album` holding the corpus image `bad.iso`, served with read errors on the multichannel
/// area's two tables.
fn setup() -> Setup {
    setup_as("Album", 0, |tree| tree)
}

/// The three copies of the master table of contents of [`IMAGE`], as byte ranges.
fn master_copies(_data: &[u8]) -> Vec<Range<u64>> {
    (0..3).map(|c| (510 + 10 * c) * SECTOR..(520 + 10 * c) * SECTOR).collect()
}

/// [`setup`] with the ranges that `faults` gives for the image's bytes, failing with `errno`.
fn setup_with(faults: impl Fn(&[u8]) -> Vec<Range<u64>>, errno: Errno) -> Setup {
    setup_full("Album", 0, faults, errno, |tree| tree)
}

/// [`setup`] with the image in `folder`, beside `others` images that read well, in a tree made by `with`.
fn setup_as(folder: &str, others: usize, with: impl FnOnce(Tree) -> Tree) -> Setup {
    setup_full(folder, others, multichannel_tables, Errno::EIO, with)
}

/// [`setup_with`] and [`setup_as`] together.
fn setup_full(
    folder: &str,
    others: usize,
    faults: impl Fn(&[u8]) -> Vec<Range<u64>>,
    errno: Errno,
    with: impl FnOnce(Tree) -> Tree,
) -> Setup {
    static ALONE: Mutex<()> = Mutex::new(());
    let alone = ALONE.lock().unwrap_or_else(|p| p.into_inner());
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Info);
    seek_cache().release_retired();
    let base = tempfile::tempdir().unwrap();
    let (src, mnt) = (base.path().join("src"), base.path().join("mnt"));
    std::fs::create_dir_all(src.join(folder)).unwrap();
    std::fs::create_dir_all(&mnt).unwrap();
    let data = std::fs::read(corpus().join(IMAGE)).unwrap();
    let faults = faults(&data);
    let (cleared, stalled) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let opens = Arc::new(AtomicUsize::new(0));
    let fs = FaultFs {
        data,
        faults,
        cleared: cleared.clone(),
        stalled: stalled.clone(),
        opens: opens.clone(),
        errno,
    };
    let mut config = Config::default();
    config.mount_options = vec![MountOption::RO, MountOption::FSName("sacdfs-fault-test".to_owned())];
    let session = Session::new(fs, &mnt, &config).unwrap().spawn().unwrap();
    let start = Instant::now();
    while !mnt.join("bad.iso").is_file() {
        assert!(start.elapsed() < Duration::from_secs(30), "timed out waiting for the mount");
        std::thread::sleep(Duration::from_millis(20));
    }
    settle_lseek(&mnt.join("bad.iso"));
    opens.store(0, Ordering::SeqCst);
    std::os::unix::fs::symlink(mnt.join("bad.iso"), src.join(folder).join("bad.iso")).unwrap();
    for i in 0..others {
        common::link(corpus().join(IMAGE), src.join(folder).join(format!("good{i:02}.iso"))).unwrap();
    }
    let tree = with(Tree::with_options(
        SourceDir::scan_with(&src, &Sidecars::standard(), None).unwrap(),
        Tuning::default(),
        Output::dsf_only(),
    ));
    let folder = PathBuf::from(folder);
    Setup { _alone: alone, base, folder, tree, cleared, stalled, opens, _session: session }
}

/// The names in directory `path`, sorted.
fn names(tree: &Tree, path: &Path) -> Option<Vec<String>> {
    let listed = tree.children(tree.resolve(path)?)?;
    let mut v: Vec<String> = listed.iter().map(|e| e.name.to_string_lossy().into_owned()).collect();
    v.sort();
    Some(v)
}

impl Setup {
    /// The directory that lists the image's areas: its own, or with `--flatten` its folder.
    fn disc(&self) -> PathBuf {
        let own = self.folder.join("bad");
        if self.tree.resolve(&own).is_some() || self.folder.iter().count() == 1 {
            own
        } else {
            self.folder.clone()
        }
    }

    /// The areas shown of the image, if it is listed.
    fn areas(&self) -> Option<Vec<String>> {
        names(&self.tree, &self.disc()).filter(|v| !v.is_empty())
    }

    /// Asks for the areas until they are `want`; meanwhile they are only ever `before`.
    fn until(&self, want: &[&str], before: Option<&[&str]>) -> Duration {
        let start = Instant::now();
        loop {
            let now = self.areas();
            if now.as_ref().is_some_and(|v| v == want) {
                return start.elapsed();
            }
            assert_eq!(
                now.as_deref(),
                before.map(|b| b.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()).as_deref()
            );
            assert!(start.elapsed() < Duration::from_secs(60), "never showed {want:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The log lines about this test's image that have `text`.
    fn logged(&self, text: &str) -> Vec<String> {
        lines_in(self.base.path(), text)
    }

    /// The node of the first stereo track.
    fn track(&self) -> Arc<Node> {
        let area = self.tree.resolve(&self.disc().join("Stereo")).unwrap();
        let first = self.tree.children(area).unwrap().iter().find(|e| !e.is_dir).unwrap().ino;
        self.tree.get(first).unwrap()
    }
}

const STEREO: &[&str] = &["Stereo"];
const WHOLE: &[&str] = &["Multichannel", "Stereo"];

/// A read error that lasts: both tables of the multichannel area fail. The disc is not shown while it is
/// tried again, `EIO_TRIES` opens over 3 s at least, and then with its stereo area. One warning names the
/// missing area and the error, and nothing of it goes to the saved seek index.
#[test]
fn a_lasting_read_error_in_an_area_table_shows_the_other_area_with_a_warning() {
    common::skip_without_fuse!();
    let s = setup();
    let (scanned, saved) = (s.opens.load(Ordering::SeqCst), seek_cache().live_count());
    let took = s.until(STEREO, None);
    assert!(took >= Duration::from_secs(3), "shown incomplete after {took:?}");
    assert!(s.opens.load(Ordering::SeqCst) >= scanned + sacdfs::tree::EIO_TRIES as usize);
    let warned = s.logged("the disc is shown incomplete");
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains("multichannel") && warned[0].contains("(os error 5)"), "{warned:?}");
    assert_eq!(seek_cache().live_count(), saved, "the incomplete disc is saved to the seek index");
    // Neither the listing nor the missing name is one the kernel may keep.
    let disc = s.tree.resolve(&s.disc()).unwrap();
    assert!(s.tree.retrying(disc));
    assert_eq!(
        (s.tree.keep_listing(disc, true), s.tree.keep_listing(disc, true)),
        (Some(false), Some(false))
    );
    // Later looks find the error still there: nothing changes, and no line is added.
    let opens = s.opens.load(Ordering::SeqCst);
    let start = Instant::now();
    while s.opens.load(Ordering::SeqCst) == opens {
        assert!(start.elapsed() < Duration::from_secs(30), "not looked at again");
        assert_eq!(s.areas().unwrap(), STEREO);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(s.areas().unwrap(), STEREO);
    assert_eq!(s.logged("the disc is shown incomplete").len(), 1);
}

/// A read error that ends: the next try shows the whole disc, both areas, and no incomplete one before.
#[test]
fn a_read_error_that_ends_brings_the_whole_disc_at_the_next_try() {
    common::skip_without_fuse!();
    let s = setup();
    assert_eq!(s.areas(), None, "shown without an area while the error lasts");
    s.cleared.store(true, Ordering::SeqCst);
    s.until(WHOLE, None);
    assert!(s.logged("the disc is shown incomplete").is_empty());
}

/// Lets the error of an incomplete disc end: the whole disc takes its place, and a file that was open reads
/// on, under the same number, generation, size and time for the kernel.
fn grows_whole(s: &Setup) {
    let (node, saved) = (s.track(), seek_cache().live_count());
    let Node::File(open) = &*node else { panic!("not a track") };
    let reader = Reader::new(open.clone());
    let read = |r: &Reader| r.read(&Engine::new(1, 1 << 20).unwrap(), 0, open.size).unwrap().0;
    let bytes = read(&reader);

    s.cleared.store(true, Ordering::SeqCst);
    s.until(WHOLE, Some(STEREO));

    let now = s.track();
    let Node::File(new) = &*now else { panic!("not a track") };
    assert!(open.disc.is_incomplete() && !new.disc.is_incomplete());
    assert_ne!(open.disc.id, new.disc.id, "two discs under one cache key");
    assert_eq!(s.tree.kernel_generation(&node), s.tree.kernel_generation(&now));
    assert_eq!((open.size, s.tree.mtime(&node)), (new.size, s.tree.mtime(&now)));
    assert!(open.disc.fresh(), "the open file is stale");
    assert!(read(&reader) == bytes, "the open file reads other data");
    assert!(read(&Reader::new(new.clone())) == bytes, "the new file reads other data");
    assert_eq!(seek_cache().live_count(), saved + 1, "the whole disc is saved to the seek index");
    assert!(!s.tree.retrying(s.tree.resolve(&s.disc()).unwrap()));
    assert_eq!(s.logged("every area can be read again").len(), 1);
}

/// A read error that ends after the disc was shown incomplete: the whole disc appears without a restart, on
/// a mount that watches SOURCE and on one that does not, and with `--flatten`.
#[test]
fn an_incomplete_disc_becomes_whole_when_the_error_ends() {
    common::skip_without_fuse!();
    for (folder, flatten, watch) in [
        ("Album", false, false),
        ("Album", false, true),
        ("Artist/Album", true, false),
        ("Artist/Album", true, true),
    ] {
        let s = setup_as(folder, 0, |tree| {
            let tree = tree.with_flatten(flatten);
            if watch { tree.watching(&Sidecars::standard()) } else { tree }
        });
        s.until(STEREO, None);
        grows_whole(&s);
    }
}

/// The same for a disc that was let go of for memory and opened again meanwhile: it is still incomplete
/// then, at once, and becomes whole.
#[test]
fn an_incomplete_disc_let_go_of_for_memory_becomes_whole() {
    common::skip_without_fuse!();
    let s = setup_as("Album", 14, |tree| tree.with_listing_budget(Some(1)));
    s.until(STEREO, None);
    let bad = s.tree.resolve(&s.disc()).unwrap();
    let closed =
        || matches!(s.tree.get(bad).as_deref(), Some(Node::Dir(d)) if matches!(d.kind, DirKind::Closed(_)));
    let mut rounds = 0;
    while !closed() {
        assert!(rounds < 50, "never let go of");
        rounds += 1;
        for i in 0..14 {
            names(&s.tree, &s.folder.join(format!("good{i:02}/Stereo"))).unwrap();
        }
    }
    assert_eq!(s.areas().unwrap(), STEREO);
    seek_cache().release_retired();
    s.cleared.store(true, Ordering::SeqCst);
    s.until(WHOLE, Some(STEREO));
}

/// A look at an incomplete disc that hangs holds up no listing.
#[test]
fn a_look_that_hangs_holds_up_no_listing() {
    common::skip_without_fuse!();
    let s = setup();
    s.until(STEREO, None);
    s.stalled.store(true, Ordering::SeqCst);
    let opens = s.opens.load(Ordering::SeqCst);
    let start = Instant::now();
    let mut after = 0;
    // On until the look hangs, and for a while then.
    while after < 40 {
        assert!(start.elapsed() < Duration::from_secs(30), "not looked at again");
        let asked = Instant::now();
        assert_eq!(s.areas().unwrap(), STEREO);
        s.tree.sweep();
        assert!(asked.elapsed() < Duration::from_secs(2), "a listing waited {:?}", asked.elapsed());
        after += usize::from(s.opens.load(Ordering::SeqCst) > opens);
        std::thread::sleep(Duration::from_millis(50));
    }
    s.stalled.store(false, Ordering::SeqCst);
    s.cleared.store(true, Ordering::SeqCst);
    s.until(WHOLE, Some(STEREO));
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
        assert_eq!(s.areas(), None);
        std::thread::sleep(Duration::from_millis(100));
    }
    // The last try may still be closing its files when its line is logged: look from a quiet moment on.
    std::thread::sleep(Duration::from_millis(1500));
    let opens = s.opens.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(s.areas(), None);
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
    assert_eq!(s.areas(), None, "shown without an area after a read error");
    let opens = s.opens.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(s.areas(), None);
    assert_eq!(s.opens.load(Ordering::SeqCst), opens, "opened again");
}
