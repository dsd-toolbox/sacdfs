// SPDX-License-Identifier: GPL-3.0-or-later

//! [`Volume`]: the requests every front end asks, answered from the tree and the engine.
//!
//! What is in memory already (the attributes of a node made already) is answered on the
//! caller's thread; everything that may read the source (lookups and listings, which open
//! images, opens, reads) is moved with its reply to a pool of request threads, reads to one
//! and metadata to another, so that a slow or stalled source does not hold up the requests of
//! the others (#63). Each moved request is watched: one that waits longer than the request
//! timeout is failed with [`Error::Io`] ([`crate::watchdog`], #72), and an image with several
//! reads blocked past it has its new reads failed at once, so that clients retrying through a
//! long hang can't take every read thread ([`super::HUNG_READS_PER_IMAGE`], #241).

use std::collections::{HashMap, hash_map};
use std::ffi::{OsStr, OsString};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use super::{Error, ImageReads, ShareSize, Workers};
use crate::engine::Engine;
use crate::track::Reader;
use crate::tree::{Entry, Node, ROOT, SidecarFile, Tree};
use crate::watchdog::{self, Fail, Watchdog, What};

/// How long a client may cache entries and attributes: the tree never changes.
pub const TTL: Duration = Duration::from_secs(24 * 3600);

/// How long a reading of the source's size is used before it is read again.
const STATFS_REFRESH: Duration = Duration::from_secs(60);

/// A reply that takes a request's result. A front end implements it for its replies, once per
/// kind of result; the core calls it once, on any thread.
pub trait Reply<T>: Fail {
    /// Answers the request with `r`.
    fn reply(self, r: Result<T, Error>);
}

/// The reply of a read: the bytes, borrowed for the call.
pub trait DataReply: Fail {
    /// Answers the read with `data`.
    fn data(self, data: &[u8]);
}

/// A file or a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
}

/// The attributes of a file or folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attr {
    pub ino: u64,
    pub size: u64,
    /// In 512-byte blocks.
    pub blocks: u64,
    pub atime: SystemTime,
    pub mtime: SystemTime,
    pub ctime: SystemTime,
    pub crtime: SystemTime,
    pub kind: Kind,
    pub perm: u16,
    pub nlink: u32,
    pub uid: u32,
    pub gid: u32,
    pub blksize: u32,
}

/// The generation the kernel is told for every folder art file (#631), whatever its
/// [`EntryAttr::generation`].
///
/// *Why:* the kernel treats a node number that comes back with another generation as another
/// file: it marks the old inode bad, and every reader that holds it (an open, an `fstat`, a
/// read in progress) gets `EIO`, although sacdfs holds the old file open and could go on
/// serving it. A cover replaced while it is read did exactly that. So the rule for the
/// kernel is: **a node number is told with one generation for as long as it is told at
/// all.** The real generation, which tells a handle to the old file from one to the new, stays
/// in [`EntryAttr::generation`] for the network file server, which keeps no inode of its own.
pub const ART_KERNEL_GENERATION: u64 = 1;

/// An entry as a lookup finds it: how long the client may keep it, its attributes and its
/// generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryAttr {
    pub ttl: Duration,
    pub attr: Attr,
    /// The generation of the file as it is now: what a network file handle holds.
    pub generation: u64,
    /// The generation to tell the kernel: [`ART_KERNEL_GENERATION`] for folder art, else
    /// `generation`.
    pub kernel_generation: u64,
}

/// A reply that wants the file handle only, for the network file server: [`Opened`] without how
/// the kernel is to read.
struct Plain<R>(R);

impl<R: Fail> Fail for Plain<R> {
    fn fail(self, err: Error) {
        self.0.fail(err);
    }
}

impl<R: Reply<u64>> Reply<Opened> for Plain<R> {
    fn reply(self, r: Result<Opened, Error>) {
        self.0.reply(r.map(|o| o.fh));
    }
}

/// A file handle, and how the kernel is to read through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opened {
    pub fh: u64,
    pub caching: Caching,
}

/// What the kernel does with the pages of a file it has read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caching {
    /// Keeps them at the next open (`FOPEN_KEEP_CACHE`): a track file's bytes change under its number
    /// only with its tag, and then it is opened in one of the other two ways.
    Keep,
    /// Drops them at each open. *Why:* folder art keeps its number and generation (#631) when
    /// replaced, so a same-size replacement is told by nothing but its time, which the kernel
    /// does not compare; it used to be told by the new inode. Also the first opens of a track file
    /// after its tag changed (#1115).
    Drop,
    /// Reads past what it knows and keeps nothing (`FOPEN_DIRECT_IO`): folder art whose source
    /// file changed since it was listed (#628) is served as the file is now, and the size the
    /// kernel holds would cut it. Also a track file whose tag changed while a handle from before
    /// still reads through the kernel's pages (#1115).
    Direct,
}

/// What a lookup found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup {
    Found(EntryAttr),
    /// The name is missing from the folder, and stays missing for `ttl` (a negative entry, #61).
    Missing {
        ttl: Duration,
    },
}

/// An open folder: what becomes of the client's cached listing of it (#205).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirOpen {
    /// It is still the folder's listing: the client keeps it.
    Keep,
    /// The client drops it, and caches the listing this open reads.
    Renew,
    /// The client reads past it: it may hold an old listing that it would not drop (see
    /// [`Volume::listings_stay_cached`]).
    Bypass,
}

/// What `access` is asked about; reading is always allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Access {
    pub write: bool,
    pub execute: bool,
}

/// The size of the volume, as `statfs` reports it: the images' total, all of it used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatFs {
    /// Blocks of `frsize` bytes.
    pub blocks: u64,
    pub frsize: u32,
    /// The preferred block size.
    pub bsize: u32,
    /// Files and folders.
    pub files: u64,
    /// Longest name, in bytes.
    pub namelen: u32,
}

/// A folder's listing: `.`, `..` and its entries, borrowed from the tree.
#[derive(Debug, Clone)]
pub struct Listing {
    ino: u64,
    parent: u64,
    children: Arc<Vec<Entry>>,
}

impl Listing {
    /// The entries from position `offset` on, `.` and `..` first: each with the position of
    /// the one after it, its inode number, its kind and its name.
    pub fn entries(&self, offset: u64) -> impl Iterator<Item = (u64, u64, Kind, &OsStr)> + '_ {
        let dots = [(self.ino, Kind::Dir, OsStr::new(".")), (self.parent, Kind::Dir, OsStr::new(".."))];
        let entries = dots.into_iter().chain(
            self.children
                .iter()
                .map(|e| (e.ino, if e.is_dir { Kind::Dir } else { Kind::File }, e.name.as_os_str())),
        );
        entries
            .enumerate()
            .skip(offset as usize)
            .map(|(i, (ino, kind, name))| (i as u64 + 1, ino, kind, name))
    }
}

/// The entries of a folder with what [`Volume::lookup`] gives for each: the position of the
/// one after it, its name, its entry.
pub type ListingPlus = Vec<(u64, OsString, EntryAttr)>;

/// The filesystem, as every front end sees it.
#[derive(Debug)]
pub struct Volume {
    shared: Arc<Shared>,
    engine: Arc<Engine>,
    /// Reads, decoding or copying.
    requests: Workers,
    /// Metadata requests that may read the source (lookups, listings, opens): see
    /// [`Volume::serve`].
    meta: Workers,
    watchdog: Watchdog,
    /// Reads running per image, to stop a hung image taking every read thread (#241).
    image_reads: Arc<ImageReads>,
    /// The size `statfs` reports, and when it was read: see [`Volume::statfs`].
    size: Arc<Mutex<ShareSize>>,
    /// Decodes a folder's heads after a player's probe, while the mount is idle (#510).
    warm: Arc<crate::warm::Warmer>,
}

impl Drop for Volume {
    fn drop(&mut self) {
        self.warm.close();
    }
}

/// Makes the client forget the size and times it holds of a file number, so that it asks again;
/// `false` if it could not be told.
type ForgetAttrs = Box<dyn Fn(u64) -> bool + Send + Sync>;

/// Where the front end says how the kernel is told to ask for a file's size again (#1115), once it can
/// be told something: after the mount, when the [`Volume`] is the session's already.
#[derive(Clone, Default)]
pub struct Notices(Arc<OnceLock<ForgetAttrs>>);

impl Notices {
    /// Sets how the client is told; the first call counts.
    pub fn connect(&self, forget: impl Fn(u64) -> bool + Send + Sync + 'static) {
        let _ = self.0.set(Box::new(forget));
    }

    /// Whether the client can be told of a change.
    fn connected(&self) -> bool {
        self.0.get().is_some()
    }

    fn forget_attrs(&self, ino: u64) -> bool {
        self.0.get().is_some_and(|forget| forget(ino))
    }
}

impl std::fmt::Debug for Notices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Notices").field(&self.0.get().is_some()).finish()
    }
}

/// Which bytes of a track file the kernel's cached pages hold (#1115).
///
/// The kernel keeps pages and size per file number, and a file whose tag changes keeps its number
/// (another one would fail its readers, #641). So a handle that reads through the cache and is
/// open from before a change, and one opened after it, must not both fill the cache.
#[derive(Debug)]
struct Pages {
    /// The file they are of: its [`crate::track::TrackFile::changes`] and generation. The generation
    /// too, as a file let go of for memory starts to count again.
    of: (u32, u64),
    /// The open handles that read through them.
    readers: u32,
    /// Whether the pages from before the last change are known to be gone; until then each open
    /// drops them ([`Caching::Drop`]). *Why not only the first:* the kernel may finish a second
    /// open before it has acted on the reply to the first.
    clean: bool,
}

/// The least number of files in [`KnownPages`] at which those of the tree are looked for.
const PAGES_LOOK: usize = 1024;

/// [`Pages`] of the track files opened through the kernel, by number.
///
/// *Bounded (#1127):* the entries of files the tree no longer has are dropped each time the table has
/// doubled, so that it does not grow with every album that comes and goes. The kernel may still hold
/// pages of such a file, and its number comes back with its path. So from the first drop on, a number
/// not in the table is taken for a file that changed: its first open drops the pages. That takes a
/// kernel that can be told of a change ([`Notices`]); without one, nothing is dropped.
#[derive(Debug)]
struct KnownPages {
    files: HashMap<u64, Pages>,
    /// Entries at which the next look for files that went is due.
    look_at: usize,
    /// Whether an entry was ever dropped.
    dropped: bool,
}

impl KnownPages {
    fn new() -> KnownPages {
        KnownPages { files: HashMap::new(), look_at: PAGES_LOOK, dropped: false }
    }

    /// Notes that the kernel holds `pages` of file `ino`. `keep` says whether the entry of
    /// a file that nobody reads stays.
    fn insert(&mut self, ino: u64, pages: Pages, keep: impl Fn(u64) -> bool) {
        if self.files.len() >= self.look_at {
            let before = self.files.len();
            self.files.retain(|&i, p| p.readers > 0 || keep(i));
            self.dropped |= self.files.len() < before;
            self.look_at = (2 * self.files.len()).max(PAGES_LOOK);
        }
        self.files.insert(ino, pages);
    }
}

/// An open file, its number, and what it is to the kernel's cached pages.
#[derive(Debug)]
struct Handle {
    ino: u64,
    open: Open,
    via: Via,
}

/// How the reads of a handle come here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Via {
    /// From a network file server, which looks after its own clients, or not a track file.
    Other,
    /// Past the kernel's pages.
    Direct,
    /// Through them: counted in [`Pages::readers`].
    Cache,
    /// The same, opened with [`Caching::Drop`]: its first read shows that they were dropped.
    CleanCache,
}

/// What the request threads share with the filesystem.
#[derive(Debug)]
struct Shared {
    tree: Arc<Tree>,
    /// The open files, by file handle.
    handles: Mutex<HashMap<u64, Handle>>,
    /// The track files opened through the kernel.
    pages: Mutex<KnownPages>,
    notices: Notices,
    next_fh: AtomicU64,
    uid: u32,
    gid: u32,
    /// Set for a client that does not drop a cached listing at [`DirOpen::Renew`] (#326): the
    /// folders it may have cached a listing of, and whether that listing has been made again
    /// since. At most one entry per folder of the tree.
    cached_listings: OnceLock<Mutex<HashMap<u64, bool>>>,
}

/// An open file.
#[derive(Debug, Clone)]
enum Open {
    /// A track file, read through the engine.
    Track(Arc<Reader>),
    /// A sidecar file: its source file, open, and its node.
    Sidecar(Arc<SidecarOpen>, Arc<SidecarFile>),
    /// A file of the upsampled view: read through its cache.
    Up(Arc<crate::upsample::UpFile>),
}

/// A sidecar's source file, open, with its place under the bound on open sidecar files
/// ([`super::sidecar_slots`]), given back with the file.
#[derive(Debug)]
struct SidecarOpen {
    file: std::fs::File,
    _slot: super::sidecar_slots::Slot,
}

impl Open {
    /// The node the handle was opened on: what its attributes are answered from once the
    /// tree has freed it (its image or file removed from SOURCE, #153).
    fn node(&self) -> Node {
        match self {
            Open::Track(r) => Node::File(r.file.clone()),
            Open::Sidecar(_, s) => Node::Sidecar(s.clone()),
            Open::Up(u) => Node::Up(u.clone()),
        }
    }
}

/// Reads of view files in progress: each runs on a thread of its own (see [`read_up`]).
static UP_READS: AtomicU64 = AtomicU64::new(0);
/// How many may run at once; past it a read fails with EIO ("busy") at once, so that waiting
/// readers never take every thread of the process.
const UP_READS_MAX: u64 = 64;

thread_local! {
    /// The buffer a pool thread builds each read in, kept for the next: a read of a view file is up to
    /// 1 MiB, and one allocated, zeroed and freed for every read of the kernel is what the memory of a
    /// soak followed (see [`UpPool`]).
    static UP_SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The threads that run view reads. A read takes an idle one, or starts one when none is idle (the bound on
/// reads in progress, [`UP_READS_MAX`], bounds the threads); a thread that has had nothing to do for
/// [`UP_IDLE`] ends. *Why not a new thread for every read:* with direct I/O every read of the kernel reaches
/// the daemon, and a soak of the view grew by about 140 KiB a minute in resident size although the live heap is
/// exactly flat (measured, no code holds that memory) while the same view opened without direct I/O did not
/// grow; threads kept for their next read are the one difference in how reads are run that is not forced by
/// the kernel's. (Whether this removes the growth is measured in the lab, not claimed here.)
struct UpPool {
    state: Mutex<UpState>,
    wake: std::sync::Condvar,
    /// Tests only: the next thread start fails.
    #[cfg(test)]
    fail_spawn: std::sync::atomic::AtomicBool,
}

struct UpState {
    jobs: std::collections::VecDeque<Box<dyn FnOnce() + Send>>,
    workers: usize,
    idle: usize,
}

/// How long a thread of the pool waits for another read before it ends.
const UP_IDLE: Duration = Duration::from_secs(60);

fn up_pool() -> &'static UpPool {
    static POOL: std::sync::OnceLock<UpPool> = std::sync::OnceLock::new();
    POOL.get_or_init(UpPool::new)
}

impl UpPool {
    fn new() -> UpPool {
        UpPool {
            state: Mutex::new(UpState { jobs: std::collections::VecDeque::new(), workers: 0, idle: 0 }),
            wake: std::sync::Condvar::new(),
            #[cfg(test)]
            fail_spawn: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Runs `job` on an idle thread, or on a new one; `Err` if none could be started (the job is dropped).
    fn run(&'static self, job: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        let mut st = self.state.lock().unwrap_or_else(|p| p.into_inner());
        st.jobs.push_back(job);
        if st.idle >= st.jobs.len() {
            self.wake.notify_one();
            return Ok(());
        }
        st.workers += 1;
        // The lock stays held while the thread starts (the new thread's first act is to wait for it), so
        // that the job to take back on a failure is still the caller's own, the last one queued.
        #[cfg(test)]
        let started = if self.fail_spawn.swap(false, Ordering::SeqCst) {
            Err(io::Error::new(io::ErrorKind::OutOfMemory, "no thread (test)"))
        } else {
            std::thread::Builder::new().name("sacdfs-upread".to_owned()).spawn(move || self.work())
        };
        #[cfg(not(test))]
        let started = std::thread::Builder::new().name("sacdfs-upread".to_owned()).spawn(move || self.work());
        if let Err(e) = started {
            st.workers -= 1;
            st.jobs.pop_back();
            return Err(e);
        }
        Ok(())
    }

    fn work(&self) {
        let mut st = self.state.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if let Some(job) = st.jobs.pop_front() {
                drop(st);
                job();
                st = self.state.lock().unwrap_or_else(|p| p.into_inner());
                continue;
            }
            st.idle += 1;
            let (guard, timeout) = self.wake.wait_timeout(st, UP_IDLE).unwrap_or_else(|p| p.into_inner());
            st = guard;
            st.idle -= 1;
            if timeout.timed_out() && st.jobs.is_empty() {
                st.workers -= 1;
                return;
            }
        }
    }
}

/// A read of a view file: the header and tag at once, audio when the render has got that far,
/// else after the wait (`--upsample-wait`) an error. *Why a thread of its own and no request
/// thread or watchdog:* it can legitimately wait for a render for minutes, longer than the
/// request timeout, and the request threads are what every other read needs.
fn read_up(
    ino: u64,
    fh: u64,
    offset: u64,
    size: u32,
    up: Arc<crate::upsample::UpFile>,
    reply: impl DataReply,
) {
    if UP_READS.fetch_add(1, Ordering::AcqRel) >= UP_READS_MAX {
        UP_READS.fetch_sub(1, Ordering::AcqRel);
        crate::errlog::failed(
            "upsample reads",
            format_args!(
                "upsampled read of inode {ino} at {offset}: refused, {UP_READS_MAX} reads are waiting: EIO"
            ),
        );
        reply.fail(Error::Io);
        return;
    }
    let spawned = up_pool().run(Box::new(move || {
        UP_SCRATCH.with(|cell| {
            let mut buf = cell.borrow_mut();
            let r = catch_unwind(AssertUnwindSafe(|| up.read_into(offset, u64::from(size), &mut buf)));
            UP_READS.fetch_sub(1, Ordering::AcqRel);
            crate::trace_line!(
                "read fh={fh} off={offset} len={size} upsampled{}",
                if matches!(r, Ok(Ok(()))) { "" } else { " failed" }
            );
            match r {
                Ok(Ok(())) => reply.data(&buf),
                Ok(Err(e)) => {
                    crate::errlog::failed(
                        &format!("upsampled {up:?}"),
                        format_args!("upsampled read of inode {ino} at {offset}: {e}: EIO"),
                    );
                    reply.fail(Error::Io);
                }
                Err(_) => reply.fail(Error::Io),
            }
            // What this thread keeps for its next read is at most one read's worth.
            buf.clear();
            buf.shrink_to(super::MAX_READ as usize);
        });
    }));
    if let Err(e) = spawned {
        UP_READS.fetch_sub(1, Ordering::AcqRel);
        log::error!("upsample: cannot start a read thread: {e}");
    }
}

/// Reads up to `size` bytes at `offset` of `file`, fewer only at its end.
fn read_plain(file: &std::fs::File, offset: u64, size: u32) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; size as usize];
    let mut got = 0;
    while got < buf.len() {
        match crate::platform::read_at(file, &mut buf[got..], offset + got as u64) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    buf.truncate(got);
    Ok(buf)
}

impl Volume {
    /// A filesystem showing `tree`, decoding with `engine`, answering reads on
    /// `request_threads` threads (more when they are busy, see [`Workers`]), and failing a
    /// request that waits longer than [`watchdog::DEFAULT_TIMEOUT`]. Files belong to
    /// `uid`/`gid`.
    pub fn new(
        tree: Arc<Tree>,
        engine: Arc<Engine>,
        request_threads: usize,
        uid: u32,
        gid: u32,
    ) -> io::Result<Self> {
        let requests = Workers::new(request_threads, "sacdfs-read")?;
        // As many as fuser's own threads, whose waiting these take over.
        let meta = Workers::new(4, "sacdfs-meta")?;
        // Read now, while the source has just been walked.
        let size = Arc::new(Mutex::new(ShareSize::of_images(tree.image_bytes(), tree.source())));
        crate::trace::mark_start();
        let warm = crate::warm::Warmer::new(&engine, &tree);
        Ok(Volume {
            shared: Arc::new(Shared {
                tree,
                handles: Mutex::new(HashMap::new()),
                pages: Mutex::new(KnownPages::new()),
                notices: Notices::default(),
                next_fh: AtomicU64::new(1),
                uid,
                gid,
                cached_listings: OnceLock::new(),
            }),
            engine,
            requests,
            meta,
            watchdog: Watchdog::new(Some(watchdog::DEFAULT_TIMEOUT))?,
            image_reads: ImageReads::new(Some(watchdog::DEFAULT_TIMEOUT)),
            size,
            warm,
        })
    }

    /// The same filesystem, failing a request that waits longer than `timeout` (`None` or
    /// zero: requests wait as long as they take).
    pub fn with_request_timeout(mut self, timeout: Option<Duration>) -> io::Result<Self> {
        self.watchdog = Watchdog::new(timeout)?;
        self.image_reads = ImageReads::new(self.watchdog.timeout());
        Ok(self)
    }

    /// The watchdog.
    pub fn watchdog(&self) -> &Watchdog {
        &self.watchdog
    }

    /// Where the front end says how the kernel is told of a change (#1115). Without it, a file
    /// whose tag changed is read past the kernel's cache.
    pub fn notices(&self) -> Notices {
        self.shared.notices.clone()
    }

    /// The tree shown.
    pub fn tree(&self) -> &Arc<Tree> {
        &self.shared.tree
    }

    /// Answers a request that may read the source off the caller's thread: `work` runs on a
    /// metadata thread, then `answer` replies with what it found, or is given `None` if the
    /// watchdog failed the request meanwhile.
    ///
    /// *Why (#63):* fuser has 4 threads reading requests from the kernel. A lookup or
    /// listing that loads TOCs from a stalled share held one of them for as long as the
    /// share hung, and four of them stopped the whole mount, even for directories listed
    /// already. Now fuser's threads only hand the request over, and what was listed
    /// already still answers.
    fn serve<R: Fail, T: Send + 'static>(
        &self,
        what: What,
        reply: R,
        work: impl FnOnce(&Arc<Shared>) -> T + Send + 'static,
        answer: impl FnOnce(Option<R>, T) + Send + 'static,
    ) {
        let pending = self.watchdog.watch(what, reply);
        let shared = self.shared.clone();
        self.meta.spawn(move || {
            pending.running();
            let found = work(&shared);
            answer(pending.take(), found);
        });
    }

    /// Looks `name` up in folder `parent`.
    pub fn lookup(&self, parent: u64, name: &OsStr, reply: impl Reply<Lookup>) {
        let name = name.to_owned();
        self.serve(
            What::new("lookup", InName(parent, name.clone())),
            reply,
            move |sh| sh.lookup(parent, &name),
            |reply, r| {
                if let Some(reply) = reply {
                    reply.reply(r)
                }
            },
        );
    }

    /// The attributes of `ino`; `fh`, a handle open on it if the front end has one, answers
    /// for a file whose image was removed since it was opened (#153).
    pub fn getattr(&self, ino: u64, fh: Option<u64>, reply: impl Reply<(Duration, Attr)>) {
        // A node made already is answered here, from memory: no handover for the most
        // frequent request. The root first sweeps the source (#123), and a node not made
        // yet is looked for along its path: both read the source.
        if ino != ROOT {
            if let Some(node) = self.shared.tree.loaded(ino) {
                reply.reply(self.shared.getattr(ino, fh, Some(node)));
                return;
            }
        }
        self.serve(
            What::new("getattr", Ino(ino)),
            reply,
            move |sh| {
                if ino == ROOT {
                    // A scan starts at the root: changes anywhere below move its mtime first.
                    sh.tree.sweep();
                }
                // A file open from before its image was removed (#153) is answered from its
                // handle.
                let node = sh.tree.get(ino).or_else(|| sh.opened_node(ino, fh));
                sh.getattr(ino, fh, node)
            },
            |reply, r| {
                if let Some(reply) = reply {
                    reply.reply(r)
                }
            },
        );
    }

    /// Opens file `ino` for reading: a new file handle. The front end refuses an open for
    /// writing itself, with [`Error::ReadOnly`].
    ///
    /// A folder art file whose source changed since it was listed is `ESTALE` here (what a
    /// network file handle to the old file needs); [`Volume::open_by`] serves it as it is.
    pub fn open(&self, ino: u64, reply: impl Reply<u64>) {
        self.open_with(ino, 0, true, Plain(reply));
    }

    /// [`Volume::open`] for the process (thread) `pid` of the request, 0 if unknown. A network
    /// file server's process opens it for a network client (`network_server`).
    ///
    /// For the kernel: folder art whose source changed after the client looked it up is not
    /// `ESTALE` (#628). The kernel asks again once, and a second change in that short time
    /// reached the reader; there is no "again" that cannot be overtaken. The file is opened as
    /// it is now and the reply says so ([`Caching::Direct`]).
    pub fn open_by(&self, ino: u64, pid: u32, reply: impl Reply<Opened>) {
        self.open_with(ino, pid, false, reply);
    }

    fn open_with(&self, ino: u64, pid: u32, strict: bool, reply: impl Reply<Opened>) {
        // Opening a sidecar opens its source file.
        self.serve(
            What::new("open", Ino(ino)),
            reply,
            move |sh| (sh.open(ino, sh.tree.get(ino), pid, strict), sh.clone()),
            |reply, (r, sh)| match reply {
                Some(reply) => reply.reply(r),
                // Too late: the client never learns of the handle, so it is closed here.
                None => {
                    if let Ok(Opened { fh, .. }) = r {
                        sh.close(fh);
                    }
                }
            },
        );
    }

    /// Reads up to `size` bytes at `offset` of the file open as `fh` (inode `ino`, for the
    /// log), fewer only at its end.
    pub fn read(&self, ino: u64, fh: u64, offset: u64, size: u32, reply: impl DataReply) {
        let reader = match self.shared.handle(fh) {
            Some(Open::Track(r)) => r,
            Some(Open::Up(up)) => {
                self.warm.read(None);
                read_up(ino, fh, offset, size, up, reply);
                return;
            }
            Some(Open::Sidecar(file, sidecar)) => {
                self.warm.read(None);
                // The source may be slow (a network filesystem): read on a request thread.
                let pending = self.watchdog.watch(What::new("sidecar read", Ino(ino)), reply);
                self.requests.spawn(move || {
                    pending.running();
                    let r = read_plain(&file.file, offset, size);
                    crate::trace_line!(
                        "read fh={fh} off={offset} len={size} sidecar{}",
                        if r.is_ok() { "" } else { " failed" }
                    );
                    let Some(reply) = pending.take() else { return };
                    match r {
                        Ok(data) => reply.data(&data),
                        Err(e) => {
                            let target = sidecar.target.display();
                            crate::errlog::failed(
                                &format!("sidecar {target}"),
                                format_args!("sidecar {target} (inode {ino}): read at {offset}: {e}: EIO"),
                            );
                            reply.fail(Error::Io);
                        }
                    }
                });
                return;
            }
            None => {
                crate::errlog::failed(
                    &format!("handle {fh}"),
                    format_args!("read of inode {ino} at {offset}: no open file {fh}: EBADF"),
                );
                reply.fail(Error::BadHandle);
                return;
            }
        };
        // An image with reads blocked past the timeout gets no thread to block one more (#241).
        let disc = &reader.file.disc;
        let Some(counted) = self.image_reads.start(disc.id, &disc.path) else {
            let path = disc.path.display();
            crate::errlog::failed(
                &path.to_string(),
                format_args!(
                    "{path} track {} (inode {ino}): read at {offset}: refused, the image has \
                     reads blocked past the request timeout: EIO",
                    reader.file.number
                ),
            );
            reply.fail(Error::Io);
            return;
        };
        // In progress from now, while it may wait for a thread, until after its reply (#357).
        let arrival = reader.arrived();
        // Only reads of audio make a burst a probe's or a scan's: a look at headers and tags
        // decodes nothing.
        let (k0, k1) = reader.file.frames_for(offset, offset.saturating_add(u64::from(size)));
        let audio = k0 < k1;
        self.warm.read(audio.then_some(&reader.file));
        let warm = self.warm.clone();
        // The read trace (#456): timed only while it is on.
        let came = crate::trace::enabled().then(std::time::Instant::now);
        let engine = self.engine.clone();
        let tree = self.shared.tree.clone();
        let pool = self.requests.clone();
        let key = reader.file.disc.path.display().to_string();
        let what = What::keyed("read", key, ReadOf { reader: reader.clone(), offset, size });
        let pending = self.watchdog.watch(what, reply);
        self.requests.spawn(move || {
            pending.running();
            let mut trace = came.map(|came| crate::trace::ReadTrace {
                fh,
                offset,
                size,
                queued: came.elapsed(),
                ..Default::default()
            });
            let ran = came.map(|_| std::time::Instant::now());
            let result = catch_unwind(AssertUnwindSafe(|| {
                reader.read_traced(&engine, offset, u64::from(size), trace.as_mut())
            }));
            if audio {
                warm.done(&reader, &engine);
            }
            drop(counted);
            let reply = pending.take();
            if let (Some(t), Some(came), Some(ran)) = (trace.as_mut(), came, ran) {
                t.decode = ran.elapsed().saturating_sub(t.start_wait);
                if let (Ok(Ok((data, ahead))), Some(_)) = (&result, &reply) {
                    t.got = Some(data.len());
                    t.ahead = ahead.map(|a| (a.first, a.end, a.start));
                }
                // Timed at its arrival, so that the reads show in the order the client sent them.
                log::debug!(target: crate::trace::TARGET, "{} {t}", crate::trace::at(came));
            }
            let Some(reply) = reply else { return };
            match result {
                Ok(Ok((data, ahead))) => {
                    reply.data(&data);
                    drop(arrival);
                    crate::track::give_back(data);
                    if let Some(ahead) = ahead {
                        pool.spawn(move || {
                            let began =
                                (!ahead.start && crate::trace::enabled()).then(std::time::Instant::now);
                            let _ = catch_unwind(AssertUnwindSafe(|| reader.read_ahead(&engine, ahead)));
                            if let Some(began) = began {
                                crate::trace_line!(
                                    "ahead r={} frames {}-{} took={}",
                                    reader.id(),
                                    ahead.first,
                                    ahead.end,
                                    crate::trace::Ms(began.elapsed())
                                );
                            }
                        });
                    }
                }
                Ok(Err(e)) if reader.file.disc.is_replaced() => {
                    // The image file holds another disc now: the client's open file is stale,
                    // and the folder is listed again at the next request (#1037).
                    tree.note_replaced(&reader.file.disc);
                    let path = reader.file.disc.path.display();
                    crate::errlog::failed(
                        &path.to_string(),
                        format_args!(
                            "{path} track {} (inode {ino}): read at {offset}: {e}: ESTALE",
                            reader.file.number
                        ),
                    );
                    reply.fail(Error::Stale);
                }
                Ok(Err(e)) => {
                    let path = reader.file.disc.path.display();
                    crate::errlog::failed(
                        &path.to_string(),
                        format_args!(
                            "{path} track {} (inode {ino}): read at {offset}: {e}: EIO",
                            reader.file.number
                        ),
                    );
                    reply.fail(Error::Io);
                }
                Err(_) => {
                    let path = reader.file.disc.path.display();
                    crate::errlog::failed(
                        &path.to_string(),
                        format_args!(
                            "{path} track {} (inode {ino}): read at {offset} panicked: EIO",
                            reader.file.number
                        ),
                    );
                    reply.fail(Error::Io);
                }
            }
        });
    }

    /// Closes the file open as `fh`.
    pub fn release(&self, fh: u64) {
        if let Some(Open::Track(reader)) = self.shared.close(fh) {
            crate::trace_line!("close fh={fh} r={}", reader.id());
            reader.close();
        } else {
            crate::trace_line!("close fh={fh}");
        }
    }

    /// For a client that keeps a cached listing even when an open tells it to drop it (Linux
    /// 6.9 to 6.12, #326): a folder whose listing was made again is read past that cache from
    /// then on.
    pub fn listings_stay_cached(&self) {
        let _ = self.shared.cached_listings.set(Mutex::default());
    }

    /// Opens folder `ino`.
    pub fn opendir(&self, ino: u64, reply: impl Reply<DirOpen>) {
        // A folder listed already and never re-read is answered here; one that may be re-read
        // (or listed) first reads its source, on a request thread.
        if let Some(node) = self.shared.tree.loaded(ino) {
            let keep = match &*node {
                Node::Dir(_) => self.shared.tree.keep_listing(ino, false),
                _ => Some(false),
            };
            if let Some(keep) = keep {
                reply.reply(self.shared.opendir(ino, Some(node), keep));
                return;
            }
        }
        self.serve(
            What::new("opendir", Ino(ino)),
            reply,
            move |sh| {
                let keep = sh.tree.keep_listing(ino, true).unwrap_or(false);
                sh.opendir(ino, sh.tree.get(ino), keep)
            },
            |reply, r| {
                if let Some(reply) = reply {
                    reply.reply(r)
                }
            },
        );
    }

    /// The listing of folder `ino`.
    pub fn readdir(&self, ino: u64, reply: impl Reply<Listing>) {
        // Listing a directory the first time opens its images (reads their TOCs).
        let tree = self.shared.tree.clone();
        let refusing = move || tree.refusing();
        let warm = self.warm.clone();
        self.serve(
            What::new("readdir", Ino(ino)),
            reply,
            move |sh| {
                let children = sh.tree.children(ino)?;
                sh.listed(&warm, &children);
                Some((children, sh.tree.parent_of(ino)))
            },
            move |reply, found: Option<(Arc<Vec<Entry>>, u64)>| {
                let Some(reply) = reply else { return };
                let Some((children, parent)) = found else {
                    reply.reply(Err(if refusing() { Error::NoMemory } else { Error::NotDir }));
                    return;
                };
                reply.reply(Ok(Listing { ino, parent, children }));
            },
        );
    }

    /// The entries of folder `ino` from position `offset` on (`.` and `..` first), each with
    /// what its lookup gives (#205).
    pub fn readdir_plus(&self, ino: u64, offset: u64, reply: impl Reply<ListingPlus>) {
        let tree = self.shared.tree.clone();
        let refusing = move || tree.refusing();
        let warm = self.warm.clone();
        self.serve(
            What::new("readdirplus", Ino(ino)),
            reply,
            move |sh| {
                if offset == 0 {
                    if let Some(children) = sh.tree.children(ino) {
                        sh.listed(&warm, &children);
                    }
                }
                sh.listing_plus(ino, offset)
            },
            move |reply, found| {
                let Some(reply) = reply else { return };
                let Some(entries) = found else {
                    reply.reply(Err(if refusing() { Error::NoMemory } else { Error::NotDir }));
                    return;
                };
                reply.reply(Ok(entries));
            },
        );
    }

    /// Whether `ino` may be accessed as `want` asks.
    pub fn access(&self, ino: u64, want: Access, reply: impl Reply<()>) {
        if let Some(node) = self.shared.tree.loaded(ino) {
            reply.reply(Shared::access(Some(node), want));
            return;
        }
        self.serve(
            What::new("access", Ino(ino)),
            reply,
            move |sh| match sh.tree.get(ino) {
                None => Err(sh.not_found()),
                node => Shared::access(node, want),
            },
            |reply, r| {
                if let Some(reply) = reply {
                    reply.reply(r)
                }
            },
        );
    }

    /// The total size of the images found at mount, all of it used, as read-only media report
    /// (#217). With no images, the size of the source's filesystem, read at most every minute
    /// in the background so that a slow source never holds up this reply: never 0 bytes (#62).
    pub fn statfs(&self) -> StatFs {
        let size = {
            let mut s = self.size.lock().unwrap_or_else(|p| p.into_inner());
            if s.refresh && !s.refreshing && s.read.elapsed() >= STATFS_REFRESH {
                s.refreshing = true;
                let (cell, path) = (self.size.clone(), self.shared.tree.source().to_owned());
                self.requests.spawn(move || {
                    let new = ShareSize::of_source(&path);
                    *cell.lock().unwrap_or_else(|p| p.into_inner()) = new;
                });
            }
            *s
        };
        let files = self.shared.tree.len() as u64;
        StatFs { blocks: size.blocks, frsize: size.frsize, bsize: 1 << 16, files, namelen: 255 }
    }
}

impl Shared {
    /// How long the client may keep an entry of `parent` numbered `ino` (a name looked up
    /// there, or the directory's own attributes): [`TTL`], or the refresh interval when
    /// either is re-read when its source changes.
    fn ttl(&self, parent: u64, ino: u64) -> Duration {
        self.tree.live_ttl(parent).or_else(|| self.tree.live_ttl(ino)).unwrap_or(TTL)
    }

    fn attr(&self, ino: u64, node: &Node) -> Attr {
        let (kind, size, perm, nlink) = match node {
            Node::Dir(_) => (Kind::Dir, 0, 0o555, 2),
            Node::File(f) => (Kind::File, f.size, 0o444, 1),
            Node::Up(u) => (Kind::File, u.plan.size, 0o444, 1),
            Node::Sidecar(s) => (Kind::File, s.meta.size, 0o444, 1),
        };
        let mtime = self.tree.mtime(node);
        // A sidecar file shows its source file's times and blocks (#79); everything else
        // one time, its mtime.
        let (atime, ctime, blocks) = match node {
            Node::Sidecar(s) => (s.meta.atime, s.meta.ctime, s.meta.blocks),
            _ => (mtime, mtime, size.div_ceil(512)),
        };
        Attr {
            ino,
            size,
            blocks,
            atime,
            mtime,
            ctime,
            crtime: mtime,
            kind,
            perm,
            nlink,
            uid: self.uid,
            gid: self.gid,
            blksize: 1 << 16,
        }
    }

    fn handle(&self, fh: u64) -> Option<Open> {
        let mut handles = self.handles.lock().unwrap_or_else(|p| p.into_inner());
        let h = handles.get_mut(&fh)?;
        if h.via == Via::CleanCache {
            // The kernel drops the pages before the open returns to the reader, so before this.
            h.via = Via::Cache;
            if let Some(p) = self.pages().files.get_mut(&h.ino) {
                p.clean = true;
            }
        }
        Some(h.open.clone())
    }

    fn pages(&self) -> std::sync::MutexGuard<'_, KnownPages> {
        self.pages.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Forgets handle `fh`; what was open.
    fn close(&self, fh: u64) -> Option<Open> {
        let h = self.handles.lock().unwrap_or_else(|p| p.into_inner()).remove(&fh)?;
        if matches!(h.via, Via::Cache | Via::CleanCache) {
            if let Some(p) = self.pages().files.get_mut(&h.ino) {
                p.readers = p.readers.saturating_sub(1);
            }
        }
        Some(h.open)
    }

    /// Whether what is known of the kernel's pages of file `ino` is kept while nobody reads it.
    fn keeps_pages(&self, ino: u64) -> bool {
        self.tree.exists(ino) || !self.notices.connected()
    }

    /// How the kernel is to read `file`, numbered `ino`, through a new handle (#1115): through its
    /// cache, unless that may hold bytes of the file from before its tag changed.
    ///
    /// While a handle from before the change reads through the cache, new ones read past it. Once
    /// there is none, the first open drops the pages, and the kernel is told to ask for the size
    /// again: one from before the change would cut the new file.
    fn cache_track(&self, ino: u64, file: &crate::track::TrackFile) -> (Caching, Via) {
        let of = (file.changes, self.tree.generation_of(file));
        let mut told = false;
        loop {
            let mut pages = self.pages();
            let dropped = pages.dropped;
            match pages.files.get_mut(&ino) {
                None if file.changes == 0 && !dropped => {
                    pages.insert(ino, Pages { of, readers: 1, clean: true }, |i| self.keeps_pages(i));
                    return (Caching::Keep, Via::Cache);
                }
                Some(p) if p.of == of => {
                    p.readers += 1;
                    return if p.clean {
                        (Caching::Keep, Via::Cache)
                    } else {
                        (Caching::Drop, Via::CleanCache)
                    };
                }
                Some(p) if told && p.readers > 0 => return (Caching::Direct, Via::Direct),
                _ if told => {
                    pages.insert(ino, Pages { of, readers: 1, clean: false }, |i| self.keeps_pages(i));
                    return (Caching::Drop, Via::CleanCache);
                }
                _ => {}
            }
            // Not under the lock: it is a call into the kernel.
            drop(pages);
            if !self.notices.forget_attrs(ino) {
                return (Caching::Direct, Via::Direct);
            }
            told = true;
        }
    }

    /// Whether a handle from before the last change of `node`'s tag still reads through the
    /// kernel's cache. The kernel then may not keep the size it is told, so that it asks again on
    /// behalf of each handle that reads up to its end ([`Shared::getattr`]).
    fn read_as_it_was(&self, ino: u64, node: &Node) -> bool {
        let Node::File(f) = node else { return false };
        f.changes > 0 && self.pages().files.get(&ino).is_some_and(|p| p.readers > 0 && p.of.0 != f.changes)
    }

    /// The track file that the kernel's handle `fh` was opened on, if its tag has changed since.
    fn as_opened(&self, ino: u64, fh: u64, now: &Node) -> Option<Node> {
        let Node::File(now) = now else { return None };
        if now.changes == 0 {
            return None;
        }
        let handles = self.handles.lock().unwrap_or_else(|p| p.into_inner());
        match handles.get(&fh) {
            Some(Handle { ino: i, open: Open::Track(r), via })
                if *i == ino && *via != Via::Other && !Arc::ptr_eq(&r.file, now) =>
            {
                Some(Node::File(r.file.clone()))
            }
            _ => None,
        }
    }

    /// The node of a file open as `ino`, once the tree has freed it (#153): its handle
    /// (`fh`, if the client sent it, else any handle open on `ino`) answers for it until
    /// it is released.
    fn opened_node(&self, ino: u64, fh: Option<u64>) -> Option<Arc<Node>> {
        let handles = self.handles.lock().unwrap_or_else(|p| p.into_inner());
        let by_fh = fh.and_then(|fh| handles.get(&fh)).filter(|h| h.ino == ino);
        by_fh.or_else(|| handles.values().find(|h| h.ino == ino)).map(|h| Arc::new(h.open.node()))
    }

    /// The error for a number the tree doesn't find: [`Error::NoMemory`] if it isn't looking,
    /// for lack of memory (#237).
    fn not_found(&self) -> Error {
        if self.tree.refusing() { Error::NoMemory } else { Error::NotFound }
    }

    fn lookup(&self, parent: u64, name: &OsStr) -> Result<Lookup, Error> {
        let mut negative = false;
        let mut volatile = false;
        let ino = match name.as_encoded_bytes() {
            // The kernel's export code asks for `.` of an inode number from a file handle
            // and for `..` of a directory, to rebuild its path.
            b"." => self.tree.get(parent).map(|_| parent),
            b".." => match self.tree.get(parent).as_deref() {
                Some(Node::Dir(d)) => Some(d.parent),
                Some(Node::File(_) | Node::Sidecar(_) | Node::Up(_)) => return Err(Error::NotDir),
                None => None,
            },
            _ => {
                // Art in an area is checked against its source, and asked about again each time (#235).
                let (ino, art) = self.tree.lookup_art(parent, name);
                volatile = art;
                // Not if the listing left out an image for now: it may be there at the next.
                negative = self.tree.children(parent).is_some() && !self.tree.retrying(parent);
                ino
            }
        };
        let found = ino.and_then(|ino| self.tree.get(ino).map(|n| (ino, n)));
        // Not "missing", which the kernel would remember, but short of memory (#237).
        if found.is_none() && self.tree.refusing() {
            return Err(Error::NoMemory);
        }
        match found {
            // A directory that is re-read when its source changes (#101), and what is in
            // it, is remembered for a short time only.
            Some((ino, node)) => {
                let mut entry = self.entry(parent, ino, &node);
                if volatile {
                    entry.ttl = Duration::ZERO;
                }
                Ok(Lookup::Found(entry))
            }
            // A name missing from a directory stays missing (unless the directory is re-read,
            // #101), so the kernel may remember that it is: a negative entry, cached for the
            // TTL (#61). `.` and `..` of an unknown number stay errors, for the export code.
            None if negative => Ok(Lookup::Missing { ttl: self.ttl(parent, parent) }),
            None => Err(Error::NotFound),
        }
    }

    /// The entry of `node`, numbered `ino`, in directory `parent`: how long the client may keep
    /// it, its attributes and generation.
    ///
    /// A track file keeps the full [`TTL`] even in a folder that is re-read (#205): an area is
    /// re-read for its folder art only, which never changes its tracks' names, numbers or
    /// attributes, and a changed image is a new folder in its parent. Without this, every
    /// track's name was looked up again 2 s after the last time, on every listing. With tags
    /// (#81) a track's size and time follow its tags file, and with a metadata sidecar (#899) its
    /// sidecar, so they stay short once either is in use.
    fn entry(&self, parent: u64, ino: u64, node: &Node) -> EntryAttr {
        let ttl = match node {
            // Art in an area is asked about again each time (#235), in a listing too.
            Node::Sidecar(_) if self.tree.is_area_art(parent, node) => Duration::ZERO,
            _ if self.read_as_it_was(ino, node) => Duration::ZERO,
            Node::File(_) if !(crate::tags::installed() || crate::sidecar_tags::seen()) => TTL,
            // Fixed: a view file's size, time and number follow nothing that changes under a mount.
            Node::Up(_) => TTL,
            _ => self.ttl(parent, ino),
        };
        let generation = self.tree.generation(node);
        // Folder art keeps one generation for the kernel (#631); so does a view file (#641), whose
        // bytes change under one number when its image is replaced.
        let kernel_generation = if matches!(node, Node::Sidecar(_)) {
            ART_KERNEL_GENERATION
        } else {
            self.tree.kernel_generation(node)
        };
        EntryAttr { ttl, attr: self.attr(ino, node), generation, kernel_generation }
    }

    /// The entries of directory `ino` from position `offset` on (`.` and `..` first), with
    /// what [`Shared::entry`] gives for each, for `readdirplus` (#205). A name whose node has
    /// just been let go of is left out (the next listing shows it again); `None` if `ino` is
    /// not a directory (or, short of memory, cannot be listed now).
    /// Tells the warmer of a listing of a folder with track files in it (#456).
    fn listed(&self, warm: &Arc<crate::warm::Warmer>, children: &[Entry]) {
        let first =
            children.iter().filter(|e| !e.is_dir).find_map(|e| match self.tree.loaded(e.ino).as_deref() {
                Some(Node::File(f)) => Some(f.clone()),
                _ => None,
            });
        if let Some(f) = first {
            warm.listed(&f);
        }
    }

    fn listing_plus(&self, ino: u64, offset: u64) -> Option<ListingPlus> {
        let children = self.tree.children(ino)?;
        let parent = self.tree.parent_of(ino);
        let dots = [(ino, OsStr::new(".")), (parent, OsStr::new(".."))];
        let names = dots.into_iter().chain(children.iter().map(|e| (e.ino, e.name.as_os_str())));
        let mut out = Vec::new();
        for (i, (child, name)) in names.enumerate().skip(offset as usize) {
            let Some(node) = self.tree.get(child) else {
                if self.tree.refusing() {
                    return None;
                }
                // The kernel caches this page without the name: not past the next open.
                self.tree.unkeep_listing(ino);
                continue;
            };
            // `.` and `..` are not entries of `ino`: the kernel links neither, only lists them.
            out.push((i as u64 + 1, name.to_owned(), self.entry(ino, child, &node)));
        }
        Some(out)
    }

    /// The attributes of `node`, numbered `ino`. A handle `fh` of the kernel's from before the
    /// file's tag changed gets those of the file it was opened on, for this one time (#1115): the
    /// kernel asks with a handle when it reads up to the end it knows, and ends the read there.
    fn getattr(&self, ino: u64, fh: Option<u64>, node: Option<Arc<Node>>) -> Result<(Duration, Attr), Error> {
        let Some(node) = node else { return Err(self.not_found()) };
        if let Some(old) = fh.and_then(|fh| self.as_opened(ino, fh, &node)) {
            return Ok((Duration::ZERO, self.attr(ino, &old)));
        }
        let ttl = if self.read_as_it_was(ino, &node) { Duration::ZERO } else { self.ttl(ino, ino) };
        Ok((ttl, self.attr(ino, &node)))
    }

    /// Opens `node`: a new file handle.
    fn open(&self, ino: u64, node: Option<Arc<Node>>, pid: u32, strict: bool) -> Result<Opened, Error> {
        let Some(node) = node else { return Err(self.not_found()) };
        // New readers wait out a shortage, so that the ones reading now go on (#237).
        if self.tree.refusing() && matches!(&*node, Node::File(_)) {
            return Err(Error::NoMemory);
        }
        // The image file holds another disc now (#1037): its folder is listed again here, and the
        // client told to look the name up again, which the kernel does by itself: the open then
        // gets the new disc's file, with its size, or finds the name gone.
        let disc = match &*node {
            Node::File(f) => Some(&f.disc),
            Node::Up(u) => Some(&u.plain.disc),
            Node::Sidecar(_) | Node::Dir(_) => None,
        };
        if let Some(disc) = disc.filter(|d| !d.fresh()) {
            self.tree.renew_replaced(disc);
            return Err(Error::Stale);
        }
        let mut caching = Caching::Keep;
        let mut via = Via::Other;
        let open = match &*node {
            Node::File(file) => {
                if !strict {
                    (caching, via) = self.cache_track(ino, file);
                }
                Open::Track(Arc::new(Reader::opened_by(file.clone(), pid, network_server)))
            }
            Node::Sidecar(s) => {
                // Bounded, so that sidecars held open never take the descriptors images need:
                // past the bound, this client's open fails, and no other request.
                let Some(slot) = super::sidecar_slots::global().take() else {
                    let cap = super::sidecar_slots::global().cap();
                    crate::errlog::failed(
                        "sidecar open bound",
                        format_args!(
                            "sidecar {} (inode {ino}): open refused, {cap} sidecar files are open already: EMFILE",
                            s.target.display()
                        ),
                    );
                    return Err(Error::Os(crate::platform::TOO_MANY_OPEN_FILES));
                };
                match self.tree.open_sidecar_now(s) {
                    Ok((_, true)) if strict => return Err(Error::Stale),
                    Ok((file, changed)) => {
                        caching = if changed { Caching::Direct } else { Caching::Drop };
                        Open::Sidecar(Arc::new(SidecarOpen { file, _slot: slot }), s.clone())
                    }
                    Err(e) => {
                        let gone = e.kind() == io::ErrorKind::NotFound || crate::platform::is_stale(&e);
                        if gone {
                            // A cover removed or replaced: the client asks again (#235).
                            log::info!("sidecar {}: open: {e}", s.target.display());
                        } else {
                            let target = s.target.display();
                            crate::errlog::failed(
                                &format!("sidecar {target}"),
                                format_args!("sidecar {target} (inode {ino}): open: {e}"),
                            );
                        }
                        // Gone since the client was told of it (#235): it asks again, then.
                        let missing = e.raw_os_error().is_some() && e.kind() == io::ErrorKind::NotFound;
                        if missing && self.tree.art_told_lately(ino) {
                            return Err(Error::Stale);
                        }
                        return Err(e.raw_os_error().map_or(Error::Io, Error::Os));
                    }
                }
            }
            Node::Up(u) => {
                // A replaced image keeps its view file's number, so a handle held open and a new one
                // share one inode and one page cache: nothing is read from it (#641).
                caching = Caching::Direct;
                Open::Up(u.clone())
            }
            Node::Dir(_) => return Err(Error::IsDir),
        };
        let fh = self.next_fh.fetch_add(1, Ordering::Relaxed);
        if crate::trace::enabled() {
            match &open {
                Open::Track(r) => crate::trace_line!(
                    "open fh={fh} r={} pid={pid} size={} \"{}\"",
                    r.id(),
                    r.file.size,
                    crate::trace::short_name(&r.file)
                ),
                Open::Sidecar(_, s) => crate::trace_line!(
                    "open fh={fh} pid={pid} sidecar \"{}\"",
                    s.target.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
                ),
                Open::Up(u) => crate::trace_line!("open fh={fh} pid={pid} upsampled {u:?}"),
            }
        }
        self.handles.lock().unwrap_or_else(|p| p.into_inner()).insert(fh, Handle { ino, open, via });
        Ok(Opened { fh, caching })
    }

    /// Opens directory `ino` (`keep`: from [`Tree::keep_listing`]). The kernel caches every
    /// listing (#205), and keeps it at an open only while it is still the directory's: a
    /// folder that is re-read gets the cache dropped when its listing was made again.
    /// Where the kernel does not drop it ([`Volume::listings_stay_cached`]), the folder is
    /// read past the cache instead, at this and every later open: the old listing stays there.
    fn opendir(&self, ino: u64, node: Option<Arc<Node>>, keep: bool) -> Result<DirOpen, Error> {
        match node.as_deref() {
            Some(Node::Dir(_)) => {
                if let Some(cached) = self.cached_listings.get() {
                    let mut cached = cached.lock().unwrap_or_else(|p| p.into_inner());
                    match cached.entry(ino) {
                        hash_map::Entry::Vacant(first) => {
                            first.insert(false);
                        }
                        hash_map::Entry::Occupied(mut old) => {
                            if !keep {
                                old.insert(true);
                            }
                            if *old.get() {
                                return Ok(DirOpen::Bypass);
                            }
                        }
                    }
                }
                Ok(if keep { DirOpen::Keep } else { DirOpen::Renew })
            }
            Some(Node::File(_) | Node::Sidecar(_) | Node::Up(_)) => Err(Error::NotDir),
            None => Err(self.not_found()),
        }
    }

    fn access(node: Option<Arc<Node>>, want: Access) -> Result<(), Error> {
        match node.as_deref() {
            None => Err(Error::NotFound),
            Some(_) if want.write => Err(Error::ReadOnly),
            Some(Node::File(_) | Node::Sidecar(_) | Node::Up(_)) if want.execute => Err(Error::Access),
            Some(_) => Ok(()),
        }
    }
}

/// A track file read, for the log line of one that timed out.
struct ReadOf {
    reader: Arc<Reader>,
    offset: u64,
    size: u32,
}

impl std::fmt::Display for ReadOf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let file = &self.reader.file;
        write!(
            f,
            "{} track {} at offset {} ({} bytes)",
            file.disc.path.display(),
            file.number,
            self.offset,
            self.size
        )
    }
}

/// A name in a directory, for a log line.
struct InName(u64, OsString);

impl std::fmt::Display for InName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} in inode {}", self.1, self.0)
    }
}

/// An inode, for a log line.
struct Ino(u64);

impl std::fmt::Display for Ino {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "inode {}", self.0)
    }
}

/// Whether process (thread) `pid` is a network file server's: Samba's `smbd`, NFS-Ganesha's
/// `ganesha.nfsd`, or the kernel's `nfsd` or `ksmbd` threads. Its reads come from a network
/// client with its own read-ahead (#362). *Why not only the order of the reads
/// (`NETWORK_REORDER` in `track.rs`):* NFS-Ganesha's reads can reach sacdfs in order, so
/// copies behind it went undetected. *Why the thread group's name:* FUSE gives the calling
/// thread, and NFS-Ganesha's workers have names of their own. 0, or a process in another PID
/// namespace, is unknown: the order of the reads still tells, as it does wherever
/// [`crate::platform::process_name`] knows no names.
fn network_server(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    crate::platform::process_name(pid).is_some_and(|comm| is_network_server(&comm))
}

/// Whether a process named `comm` is a network file server's ([`network_server`]). Samba 4.18
/// and later name their processes `smbd[client]` or `smbd: client`, cut to 15 bytes.
fn is_network_server(comm: &str) -> bool {
    comm.starts_with("smbd") || comm == "ganesha.nfsd" || comm == "nfsd" || comm.starts_with("ksmbd")
}

#[cfg(test)]
mod network_tests {
    use super::*;

    #[test]
    fn network_servers_by_name() {
        for c in ["smbd", "smbd[192.0.2.1]", "smbd: client [", "ganesha.nfsd", "nfsd", "ksmbd:r445"] {
            assert!(is_network_server(c), "{c}");
        }
        for c in ["python3", "cat", "RoonAppliance", "Plex Media Serv", "nfsdcld", "ganesha", "sacdfs"] {
            assert!(!is_network_server(c), "{c}");
        }
        assert!(!network_server(0));
        assert!(!network_server(std::process::id()), "this test is no file server");
    }

    /// By name only: a local program named like a file server counts as one. Its reader is then
    /// treated as behind a network client: it lets an earlier player go first until it pauses
    /// or reads far ahead, and its audio is the same.
    // Process names come from /proc: Linux only (platform::process_name).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_local_process_named_smbd_counts_as_a_file_server() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("smbd");
        std::fs::copy("/bin/sleep", &fake).unwrap();
        let mut child = std::process::Command::new(&fake).arg("5").spawn().unwrap();
        let pid = child.id();
        let seen = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            network_server(pid)
        });
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(seen, "a process named smbd");
        assert!(!network_server(pid), "gone");
    }
}

#[cfg(test)]
mod known_pages_tests {
    use super::*;
    use crate::tree::{Output, SourceDir};

    /// #1127: the table had an entry for every file ever opened.
    #[test]
    fn the_files_that_went_are_dropped() {
        let pages = |readers| Pages { of: (0, 1), readers, clean: true };
        let mut known = KnownPages::new();
        // One file in ten is still there; file 5 went while it is read.
        let there = |i: u64| i % 10 == 0;
        let n = 20 * PAGES_LOOK as u64;
        for i in 0..n {
            known.insert(i, pages(u32::from(i == 5)), there);
            assert!(
                known.files.len() <= 2 * (i as usize / 10 + 1) + PAGES_LOOK,
                "{i}: {}",
                known.files.len()
            );
        }
        assert!(known.dropped);
        assert!(known.files.contains_key(&5), "a file being read");
        assert!((0..n).filter(|&i| there(i)).all(|i| known.files.contains_key(&i)), "a file of the tree");
    }

    /// The number of a file whose entry was dropped may come back while the kernel holds its old
    /// pages: they go at the first open.
    #[test]
    fn once_an_entry_was_dropped_an_unknown_file_is_opened_as_a_changed_one() {
        let dir = tempfile::tempdir().unwrap();
        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images");
        std::fs::copy(corpus.join("dsd-stereo-mch-2048.iso"), dir.path().join("disc.iso")).unwrap();
        let tree = Tree::with_options(
            SourceDir::scan(dir.path()).unwrap(),
            crate::disc::Tuning::default(),
            Output::dsf_only(),
        );
        let files: Vec<_> =
            tree.all_files().into_iter().map(|(p, f)| (tree.resolve(&p).unwrap(), f)).collect();
        let [(a, file_a), (b, file_b), ..] = &files[..] else { panic!("two files") };
        let engine = Arc::new(Engine::new(1, 1 << 20).unwrap());
        let v = Volume::new(Arc::new(tree), engine, 1, 0, 0).unwrap();
        let s = &v.shared;
        // A file the tree does not have, and a look at the next new entry.
        let gone = 3;
        let look = || {
            let mut p = s.pages();
            p.files.insert(gone, Pages { of: (0, 1), readers: 0, clean: true });
            p.look_at = 1;
        };
        look();
        assert_eq!(s.cache_track(*a, file_a), (Caching::Keep, Via::Cache));
        assert!(s.pages().files.contains_key(&gone), "dropped with no way to tell the kernel");

        s.pages().files.remove(a);
        s.notices.connect(|_| true);
        look();
        assert_eq!(s.cache_track(*a, file_a), (Caching::Keep, Via::Cache));
        assert!(!s.pages().files.contains_key(&gone));
        assert_eq!(s.cache_track(*b, file_b), (Caching::Drop, Via::CleanCache), "an unknown file");
        assert_eq!(s.cache_track(*a, file_a), (Caching::Keep, Via::Cache), "a known one");
    }
}

#[cfg(test)]
mod up_pool_tests {
    use super::*;

    /// A thread that cannot be started takes back the caller's own job, and the pool goes on.
    #[test]
    fn a_failed_thread_start_takes_back_its_own_job_and_the_pool_goes_on() {
        // A static, not a leaked box: valgrind reports a leaked box as definitely lost.
        static POOL: std::sync::LazyLock<UpPool> = std::sync::LazyLock::new(UpPool::new);
        let pool: &'static UpPool = &POOL;
        let ran = Arc::new(AtomicU64::new(0));
        // Another job is already queued (no worker yet takes it: the lock is ours to hold the picture).
        pool.state.lock().unwrap().jobs.push_back(Box::new({
            let ran = ran.clone();
            move || {
                ran.fetch_add(10, Ordering::SeqCst);
            }
        }));
        pool.fail_spawn.store(true, Ordering::SeqCst);
        let mine = ran.clone();
        let r = pool.run(Box::new(move || {
            mine.fetch_add(1000, Ordering::SeqCst);
        }));
        assert!(r.is_err(), "the start failed");
        {
            let st = pool.state.lock().unwrap();
            assert_eq!(
                (st.workers, st.jobs.len()),
                (0, 1),
                "the caller's job is gone, the other one is kept"
            );
        }
        // A start that works: the kept job and a new one both run, and the failed one never does.
        pool.run(Box::new(|| {})).unwrap();
        let start = std::time::Instant::now();
        while ran.load(Ordering::SeqCst) != 10 && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(ran.load(Ordering::SeqCst), 10, "the other job ran once, the failed one not at all");
    }
}
