// SPDX-License-Identifier: GPL-3.0-or-later

//! A stalled source (#63, #72): an image that stops answering must neither hang its
//! requests for good nor hold up the requests of other images, even while clients keep
//! retrying its reads through a long hang (#241).
//!
//! The stall is real: an image is reached through a symbolic link outside SOURCE, which is
//! pointed once sacdfs is running at a file on a small FUSE filesystem of the test's own
//! ([`Stall`]) that answers its attributes but leaves every open unanswered, just as an open
//! on a hung share blocks in the kernel. The directories of SOURCE do not change, so sacdfs
//! does not notice and re-read them. *Why not a FIFO, as before:* sacdfs opens images with
//! `O_NONBLOCK` and refuses anything but a regular file, so a FIFO no longer blocks it.
//!
//! Needs `/dev/fuse` and `fusermount3`, like `tests/mount.rs`.

// The Linux FUSE mount, or calls only Linux has; other systems run the core's tests (#419, #420).
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};

use fuser::{
    BackgroundSession, Config, Errno, FileAttr, FileHandle, FileType, Filesystem, Generation, INodeNo,
    MountOption, OpenFlags, ReplyAttr, ReplyEntry, ReplyOpen, Request, Session,
};

/// How many times longer every time limit of these tests is (see [`common::time_scale`]).
fn scale() -> u32 {
    common::time_scale()
}

/// The request timeout the mount is given.
fn timeout() -> Duration {
    Duration::from_secs(2) * scale()
}

/// How much later than the timeout a stalled request may fail: the watchdog checks every
/// half second at this timeout, and a loaded CI runner is slow.
fn slack() -> Duration {
    Duration::from_secs(4) * scale()
}

/// A fixed wait or limit of the test, scaled like the timeouts.
fn ms(n: u64) -> Duration {
    Duration::from_millis(n) * scale()
}

fn is_mounted(mountpoint: &Path) -> bool {
    let info = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let mp = mountpoint.to_str().unwrap();
    info.lines().any(|l| {
        l.split(' ').nth(4) == Some(mp) && l.split(" - ").nth(1).is_some_and(|t| t.starts_with("fuse"))
    })
}

struct Mount {
    child: Option<Child>,
    path: PathBuf,
    _dir: tempfile::TempDir,
    _cache: tempfile::TempDir,
}

impl Mount {
    fn new(source: &Path, extra: &[&str]) -> Mount {
        let dir = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_sacdfs"))
            .env("XDG_CACHE_HOME", cache.path())
            .arg("-f")
            .args(extra)
            .arg(source)
            .arg(&path)
            .spawn()
            .unwrap();
        let start = Instant::now();
        while !is_mounted(&path) {
            assert!(start.elapsed() < ms(30_000), "timed out waiting for the mount");
            std::thread::sleep(Duration::from_millis(20));
        }
        Mount { child: Some(child), path, _dir: dir, _cache: cache }
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        if is_mounted(&self.path) {
            let _ = Command::new("fusermount3").arg("-u").arg("-z").arg(&self.path).status();
        }
        if let Some(mut c) = self.child.take() {
            common::stop_gracefully(&mut c);
        }
    }
}

/// The first DSF file below `dir`.
fn first_dsf(dir: &Path) -> PathBuf {
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|e| e == "dsf") {
                return p;
            }
        }
    }
    panic!("no DSF file below {}", dir.display());
}

/// Runs `f` on a thread of its own: the result and how long it took, or `None` if it has
/// not finished after `within`.
fn timed<T: Send + 'static>(
    within: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<(T, Duration)> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let t = Instant::now();
        let r = f();
        let _ = tx.send((r, t.elapsed()));
    });
    rx.recv_timeout(within).ok()
}

/// The opens [`StallFs`] leaves unanswered, and whether it was released.
#[derive(Default)]
struct Stalled {
    opens: Vec<ReplyOpen>,
    released: bool,
}

/// A filesystem of one regular file, `stall`, whose opens are not answered until
/// [`Stall::release`]; afterwards they fail with `EIO`.
struct StallFs(Arc<Mutex<Stalled>>);

const STALL_INO: INodeNo = INodeNo(2);

fn stall_attr(ino: INodeNo) -> FileAttr {
    let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let dir = ino == INodeNo::ROOT;
    FileAttr {
        ino,
        size: if dir { 0 } else { 64 << 20 },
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

impl Filesystem for StallFs {
    fn lookup(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEntry) {
        if parent == INodeNo::ROOT && name == "stall" {
            reply.entry(&Duration::ZERO, &stall_attr(STALL_INO), Generation(0));
        } else {
            reply.error(Errno::ENOENT);
        }
    }

    fn getattr(&self, _req: &Request, ino: INodeNo, _fh: Option<FileHandle>, reply: ReplyAttr) {
        reply.attr(&Duration::ZERO, &stall_attr(ino));
    }

    fn open(&self, _req: &Request, _ino: INodeNo, _flags: OpenFlags, _kill_suid_gid: bool, reply: ReplyOpen) {
        let mut s = self.0.lock().unwrap();
        if s.released {
            reply.error(Errno::EIO);
        } else {
            s.opens.push(reply);
        }
    }
}

/// A mounted [`StallFs`].
struct Stall {
    state: Arc<Mutex<Stalled>>,
    session: Option<BackgroundSession>,
    dir: tempfile::TempDir,
}

impl Stall {
    fn new() -> Stall {
        let dir = tempfile::tempdir().unwrap();
        let state = Arc::new(Mutex::new(Stalled::default()));
        let mut config = Config::default();
        config.mount_options = vec![MountOption::RO, MountOption::FSName("sacdfs-stall-test".to_owned())];
        let session = Session::new(StallFs(state.clone()), dir.path(), &config).unwrap().spawn().unwrap();
        let s = Stall { state, session: Some(session), dir };
        let start = Instant::now();
        while !s.file().is_file() {
            assert!(start.elapsed() < ms(30_000), "timed out waiting for the stall mount");
            std::thread::sleep(Duration::from_millis(20));
        }
        s
    }

    /// The file whose opens block.
    fn file(&self) -> PathBuf {
        self.dir.path().join("stall")
    }

    /// Points `link` at the file: from then on, opening the image through it blocks.
    fn stall(&self, link: &Path) {
        let tmp = link.with_extension("tmp");
        std::os::unix::fs::symlink(self.file(), &tmp).unwrap();
        std::fs::rename(&tmp, link).unwrap();
    }

    /// Lets whatever is blocked opening the file go on (failing with `EIO`).
    fn release(&self) {
        let opens = {
            let mut s = self.state.lock().unwrap();
            s.released = true;
            std::mem::take(&mut s.opens)
        };
        for o in opens {
            o.error(Errno::EIO);
        }
    }
}

impl Drop for Stall {
    fn drop(&mut self) {
        self.release();
        drop(self.session.take());
    }
}

/// The files with extension `ext` below `dir`, sorted.
fn files_below(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == ext) {
                found.push(p);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn a_stalled_image_fails_its_requests_and_holds_up_no_other() {
    common::skip_without_fuse!();
    let corpus = common::corpus().join("images");
    // SOURCE has one directory per image, each holding a link to a link outside SOURCE
    // (`links/`) to the corpus image; `links/` is what is switched to FIFOs.
    let base = tempfile::tempdir().unwrap();
    let (src, links) = (base.path().join("src"), base.path().join("links"));
    std::fs::create_dir_all(&links).unwrap();
    let names =
        [("Listed", "dsd-stereo-mch-2048"), ("Unlisted", "dsd-1ch"), ("Other", "dst-features-2ch-6ch")];
    for (dir, id) in names {
        std::fs::create_dir_all(src.join(dir)).unwrap();
        let outer = links.join(format!("{dir}.iso"));
        std::os::unix::fs::symlink(corpus.join(format!("{id}.iso")), &outer).unwrap();
        std::os::unix::fs::symlink(&outer, src.join(dir).join(format!("{id}.iso"))).unwrap();
    }
    let secs = timeout().as_secs().to_string();
    let m = Mount::new(&src, &["--request-timeout", &secs, "--index-cache", "off"]);
    let mnt = m.path.clone();

    // A file of "Listed" is found (its image opened, its TOC read) while all is well.
    let listed = first_dsf(&mnt.join("Listed"));

    // 1. A listing that opens a stalled image (#63) fails within the timeout...
    let stall = Stall::new();
    stall.stall(&links.join("Unlisted.iso"));
    let dir = mnt.join("Unlisted");
    let listing = timed(timeout() + slack() + ms(5000), move || {
        std::fs::read_dir(&dir).and_then(|d| d.collect::<Result<Vec<_>, _>>()).map(|v| v.len())
    });
    let (r, took) = listing.expect("the listing of a stalled image hangs");
    let e = r.expect_err("the listing of a stalled image succeeded");
    assert_eq!(e.raw_os_error(), Some(libc::EIO), "{e}");
    assert!(took >= timeout() - ms(100) && took < timeout() + slack(), "failed after {took:?}");

    // 2. ... and while its thread is still blocked, the other images answer: a listing
    // and a whole file of one listed already, and the first listing of another.
    let start = Instant::now();
    let data = std::fs::read(&listed).unwrap();
    assert!(data.len() > 92 && &data[..4] == b"DSD ");
    let other = first_dsf(&mnt.join("Other"));
    assert!(std::fs::read(&other).unwrap().len() > 92);
    assert!(start.elapsed() < timeout(), "other images waited for the stalled one: {:?}", start.elapsed());

    // 3. A read of a file whose image stalls after it was opened (#72) fails within the
    // timeout too. The image is opened again once its handle is checked against its path
    // (at most once a second), which is what then blocks.
    // The file is found before the image stalls: a listing after it may open the image again
    // (the folder is scanned again once its listing is old enough, which it is when the mount is
    // slow, as under valgrind), and would then fail like the listing of step 1.
    let file = first_dsf(&mnt.join("Listed"));
    let file = file.parent().unwrap().read_dir().unwrap().map(|e| e.unwrap().path()).max().unwrap_or(file);
    stall.stall(&links.join("Listed.iso"));
    std::thread::sleep(ms(1500));
    let read = timed(timeout() + slack() + ms(5000), move || {
        // Its first frames may be cached from the reads above: read on to the stall.
        std::fs::read(&file)
    });
    let (r, took) = read.expect("a read of a stalled image hangs");
    let e = r.expect_err("a read of a stalled image succeeded");
    assert_eq!(e.raw_os_error(), Some(libc::EIO), "{e}");
    // Each request fails on its own timeout, but one read by a program can be several
    // requests: the kernel's read-ahead, then the page itself, then the program's retry
    // at the same offset (`read` reads on after a short read).
    assert!(took < 3 * timeout() + slack(), "failed after {took:?}");

    // 4. The other image still reads, start to end, while both stalled threads wait.
    let start = Instant::now();
    let mut seen = 0;
    for e in std::fs::read_dir(other.parent().unwrap()).unwrap() {
        seen += std::fs::read(e.unwrap().path()).unwrap().len();
    }
    assert!(seen > 0);
    assert!(start.elapsed() < timeout() + slack(), "the other image waited: {:?}", start.elapsed());

    stall.release();
    drop(m);
}

/// WAV reads demultiplex in a pipeline with their conversion. That reading of the image must not
/// happen on a decoder thread: a read stalled there held the thread for as long as the source
/// hung, so a stalled image's WAV reads could take every decoder thread, and then no read of any
/// other image could decode. (With more threads than stalled reads, a healthy read failed only
/// sometimes: a decoder thread waiting for its own decoding can take up a stalled read.)
#[test]
fn stalled_wav_reads_hold_no_decoder_thread() {
    common::skip_without_fuse!();
    let corpus = common::corpus().join("images");
    let base = tempfile::tempdir().unwrap();
    let (src, links) = (base.path().join("src"), base.path().join("links"));
    std::fs::create_dir_all(&links).unwrap();
    for (dir, id) in [("Stalled", "dsd-stereo-mch-2048"), ("Other", "dst-features-2ch-6ch")] {
        std::fs::create_dir_all(src.join(dir)).unwrap();
        let outer = links.join(format!("{dir}.iso"));
        std::os::unix::fs::symlink(corpus.join(format!("{id}.iso")), &outer).unwrap();
        std::os::unix::fs::symlink(&outer, src.join(dir).join(format!("{id}.iso"))).unwrap();
    }
    // Two decoder threads, as a small NAS has: two stalled reads were enough to take them.
    let secs = timeout().as_secs().to_string();
    let m = Mount::new(&src, &["--threads", "2", "--request-timeout", &secs, "--index-cache", "off"]);
    let stalled = files_below(&m.path.join("Stalled"), "wav");
    let other_dsf = files_below(&m.path.join("Other"), "dsf");
    let other_wav = files_below(&m.path.join("Other"), "wav");
    assert!(stalled.len() >= 2 && !other_dsf.is_empty() && !other_wav.is_empty());

    let stall = Stall::new();
    stall.stall(&links.join("Stalled.iso"));
    // The image's open handle is checked against its path at most once a second.
    std::thread::sleep(ms(1500));

    // Reads of the stalled image, each on a thread of its own, wait or fail.
    let wedged: Vec<_> =
        stalled.into_iter().take(2).map(|f| std::thread::spawn(move || std::fs::read(&f))).collect();
    // Waited for in the stalled filesystem, not for a fixed time: on a loaded machine the reads can
    // start late, or fail on their timeout before this thread looks. An open stays blocked after that.
    let start = Instant::now();
    while stall.state.lock().unwrap().opens.len() < 2 {
        assert!(start.elapsed() < ms(30_000), "the stalled image's reads did not stall");
        std::thread::sleep(Duration::from_millis(20));
    }

    // The other image reads on, in both formats, DST decoding included. Each read is held to the
    // timeout on its own: one that waited for the stalled image would take at least that long, and
    // the sum of the four measures the host's speed (#689).
    for f in other_wav.iter().take(2).chain(other_dsf.iter().take(2)) {
        let f = f.clone();
        let shown = f.display().to_string();
        let (r, took) = timed(timeout() + slack(), move || std::fs::read(f)).expect("a healthy read hangs");
        assert!(r.is_ok_and(|d| d.len() > 92), "{shown}: a healthy read failed, after {took:?}");
        assert!(took < timeout(), "{shown}: the other image waited: {took:?}");
    }

    stall.release();
    for t in wedged {
        assert!(t.join().unwrap().is_err(), "a read of the stalled image succeeded");
    }
    drop(m);
}

/// The periodic look at the images opened so far (#1045) opens a file that changed. When that open
/// hangs, the root's attributes, for which every request may wait, answer all the same.
#[test]
fn a_look_at_a_stalled_image_does_not_hold_up_the_root() {
    common::skip_without_fuse!();
    let corpus = common::corpus().join("images");
    let base = tempfile::tempdir().unwrap();
    let (src, links) = (base.path().join("src"), base.path().join("links"));
    std::fs::create_dir_all(&links).unwrap();
    for (dir, id) in [("Stalled", "dsd-stereo-mch-2048"), ("Other", "dsd-1ch")] {
        std::fs::create_dir_all(src.join(dir)).unwrap();
        let outer = links.join(format!("{dir}.iso"));
        std::os::unix::fs::symlink(corpus.join(format!("{id}.iso")), &outer).unwrap();
        std::os::unix::fs::symlink(&outer, src.join(dir).join(format!("{id}.iso"))).unwrap();
    }
    let secs = timeout().as_secs().to_string();
    let m = Mount::new(&src, &["--request-timeout", &secs, "--index-cache", "off"]);
    // Both images are opened while all is well.
    first_dsf(&m.path.join("Stalled"));
    let other = first_dsf(&m.path.join("Other"));

    let stall = Stall::new();
    stall.stall(&links.join("Stalled.iso"));

    // Nothing but the root's attributes is asked for, so the open that hangs is the look's. Asked
    // on for longer than the kernel keeps the attributes (2 s), so that sacdfs answers some.
    let start = Instant::now();
    let mut hung: Option<Instant> = None;
    while hung.is_none_or(|h| h.elapsed() < ms(5000)) {
        let root = m.path.clone();
        let (r, took) = timed(timeout() + slack(), move || std::fs::metadata(root)).expect("the root hangs");
        assert!(r.is_ok(), "the root's attributes failed after {took:?}: {r:?}");
        assert!(took < timeout() / 2, "the root's attributes waited for the stalled image: {took:?}");
        if hung.is_none() && !stall.state.lock().unwrap().opens.is_empty() {
            hung = Some(Instant::now());
        }
        assert!(hung.is_some() || start.elapsed() < ms(30_000), "no look opened the stalled image");
        std::thread::sleep(ms(50));
    }

    // The other image reads while the look hangs.
    let (r, took) = timed(timeout() + slack(), move || std::fs::read(other)).expect("a healthy read hangs");
    assert!(r.is_ok_and(|d| d.len() > 92), "a healthy read failed, after {took:?}");

    stall.release();
    drop(m);
}

/// The request threads of the process `pid` (named `sacdfs-read-<i>`).
fn read_threads(pid: u32) -> usize {
    std::fs::read_dir(format!("/proc/{pid}/task"))
        .map(|d| {
            d.filter_map(|t| std::fs::read_to_string(t.ok()?.path().join("comm")).ok())
                .filter(|c| c.starts_with("sacdfs-read"))
                .count()
        })
        .unwrap_or(0)
}

/// Clients that retry the reads of a stalled image after each `EIO` took one more read thread
/// each time, as the blocked threads can't be freed, until all 64 were blocked and reads of
/// every other image failed too (#241: 64 in about 24 s with these settings). An image with
/// several reads blocked past the timeout now has its new reads failed at once, without a
/// thread.
///
/// *Why the threads are counted from when the cap holds, not from the start (#272):* how many
/// threads the hang takes before that depends on the kernel, not on sacdfs. Every read the
/// kernel sends within the timeout gets a thread, and for the clients' first reads it sends
/// its read-ahead too: up to three requests per file here, and the clients share five files.
/// Some of those requests are answered (the image's open handle still serves them) and their
/// threads stay idle for 10 s (`SPARE_IDLE`) before they end. That took 8 to 18 threads
/// locally and 15 on CI, against a fixed bound of 14. What #241 changed is what comes after:
/// once 4 reads are blocked past the timeout, no read of the image gets a thread, so the
/// count must not grow from then on, however long the clients retry. Before #257 it grew by
/// about one thread per client every timeout.
#[test]
fn retrying_clients_of_a_stalled_image_leave_threads_to_the_others() {
    common::skip_without_fuse!();
    use std::os::unix::fs::FileExt;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const CLIENTS: usize = 8;
    let corpus = common::corpus().join("images");
    let base = tempfile::tempdir().unwrap();
    let (src, links) = (base.path().join("src"), base.path().join("links"));
    std::fs::create_dir_all(&links).unwrap();
    for (dir, id) in [("Stalled", "dsd-stereo-mch-2048"), ("Other", "dst-features-2ch-6ch")] {
        std::fs::create_dir_all(src.join(dir)).unwrap();
        let outer = links.join(format!("{dir}.iso"));
        std::os::unix::fs::symlink(corpus.join(format!("{id}.iso")), &outer).unwrap();
        std::os::unix::fs::symlink(&outer, src.join(dir).join(format!("{id}.iso"))).unwrap();
    }
    let secs = timeout().as_secs().to_string();
    let m = Mount::new(&src, &["--threads", "2", "--request-timeout", &secs, "--index-cache", "off"]);
    let pid = m.child.as_ref().unwrap().id();
    let stalled = files_below(&m.path.join("Stalled"), "wav");
    let mut other = files_below(&m.path.join("Other"), "dsf");
    other.truncate(2);
    other.extend(files_below(&m.path.join("Other"), "wav").into_iter().take(2));
    assert!(!stalled.is_empty() && other.len() == 4);
    #[expect(clippy::needless_collect, reason = "the files are opened before the image stalls")]
    let open: Vec<_> =
        (0..CLIENTS).map(|i| std::fs::File::open(&stalled[i % stalled.len()]).unwrap()).collect();

    let stall = Stall::new();
    stall.stall(&links.join("Stalled.iso"));
    // The image's open handle is checked against its path at most once a second.
    std::thread::sleep(ms(1500));

    // Clients read the stalled image's files on, again at once after each error. (On, as a
    // page read once comes from the kernel's cache.)
    let stop = Arc::new(AtomicBool::new(false));
    let fast_eio = Arc::new(AtomicUsize::new(0));
    let clients: Vec<_> = open
        .into_iter()
        .map(|f| {
            let (stop, fast_eio) = (stop.clone(), fast_eio.clone());
            std::thread::spawn(move || {
                let len = f.metadata().unwrap().len();
                let mut buf = vec![0u8; 65536];
                let mut at = 0;
                while !stop.load(Ordering::Relaxed) {
                    let t = Instant::now();
                    let r = f.read_at(&mut buf, at);
                    at = (at + buf.len() as u64) % len;
                    if r.is_err() && t.elapsed() < ms(500) {
                        fast_eio.fetch_add(1, Ordering::Relaxed);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            })
        })
        .collect();
    // Long enough for the clients to have taken more than half of the 64 threads, had nothing
    // stopped them.
    let start = Instant::now();
    let until = start + 7 * timeout();
    // The cap holds once a read fails at once; a second later, any read the kernel sent before
    // that has its thread. Without the cap, no read fails at once: then counted from when it
    // should have held by, the timeout and the watchdog's slack.
    while fast_eio.load(Ordering::Relaxed) == 0 && start.elapsed() < timeout() + slack() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let capped = fast_eio.load(Ordering::Relaxed) > 0;
    if capped {
        std::thread::sleep(ms(1000));
    }
    let at_cap = read_threads(pid);
    let mut most = at_cap;
    while Instant::now() < until {
        most = most.max(read_threads(pid));
        std::thread::sleep(ms(100));
    }
    // Not one more thread while the clients retry: spare threads only end.
    assert!(
        most <= at_cap,
        "the retries took read threads: {at_cap} once the cap should hold, then up to {most}"
    );
    assert!(capped, "no read of the stalled image failed at once");

    // The other image reads on, in both formats, while the clients keep retrying.
    // Each read is held to the timeout on its own: a read that waited for the stalled image
    // would take at least that long. The sum of the four is not: under valgrind on a loaded
    // host it measures the host's speed, not the behaviour (#689).
    for f in other {
        let shown = f.display().to_string();
        let (r, took) = timed(timeout() + slack(), move || std::fs::read(f)).expect("a healthy read hangs");
        assert!(r.is_ok_and(|d| d.len() > 92), "{shown}: a healthy read failed, after {took:?}");
        assert!(took < timeout(), "{shown}: the other image waited: {took:?}");
    }

    stop.store(true, Ordering::Relaxed);
    stall.release();
    for c in clients {
        c.join().unwrap();
    }
    drop(m);
}
