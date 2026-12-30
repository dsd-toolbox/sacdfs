// SPDX-License-Identifier: GPL-3.0-or-later

//! The upsampled files' disk cache and their progressive serving.
//!
//! A view file is rendered once into the cache folder (`KEY.part`, then `KEY.dsf` with a
//! `KEY.sum` that holds its SHA-256) by a background thread; a read waits for the render to pass
//! the bytes it asks for (at most `wait`), and is served from the cache file. The size, the
//! header and the tag are known from the [`Plan`] and served without a render: only a read of
//! audio starts one.
//!
//! **Files** (the Security Auditor's points 1 to 4, `docs/design.md`): every operation is relative
//! to the folder opened once ([`super::cachefs`]: no path is built from the cache root, nothing
//! is followed, the unfinished file is created exclusively with mode 0600), and a name is a
//! SHA-256 hex key, never anything from an image. A file is complete or absent: it is written as
//! `.part`, checked (size, header and tag against the plan), digested, synced, and only then
//! renamed; at start every `.part`, every `.dsf` without its `.sum` and every `.sum` without its
//! `.dsf` is removed, and what is not the cache's (another name, a link, another owner) is
//! logged and left alone. A file kept from an earlier run is checked against its stored digest
//! before it is served for the first time; a mismatch drops it (and logs), and it is rendered
//! again.
//!
//! **Who is waited for:** a read that needs audio makes the file's render wanted for as long as the
//! read lasts. A render still queued when nobody wants it any more is dropped (a scanner that reads a
//! few KiB of every file leaves one started render, not one per file); a started render keeps going
//! while someone read from it within the last `idle` (30 s: a pause, a seek) and is then cancelled,
//! or at once when a read is waiting for its slot, its partial file removed and nothing kept (a later
//! read starts again). *Why cancel and not finish:*
//! the render of a long track costs a core for minutes, and nobody is listening.
//!
//! **Limits:** `slots` renders run at once (the rest queue in order); the finished files are kept
//! up to `cap` bytes, least recently used first, and the cache leaves `min_free` bytes free on its
//! file system (what the running renders have still to write is counted); a file larger than the
//! cap is refused (a header can claim a very long track); at any of these the reader gets an error
//! at once or at the end of the wait, never a hang. A render that fails leaves nothing, and a file
//! that failed [`FAILS`] times within [`COOLING`] is refused for that long.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::cachefs::{self, CacheDir, DATA, PART, SUM, read_at, read_exact_at, write_all_at};
use super::{Error as RenderError, HEADER_LEN, Plan};
use crate::tag_bytes;

/// A file that fails this many times within [`COOLING`] is refused (EIO) for [`COOLING`].
pub const FAILS: usize = 3;
/// How many files' failure histories are kept before the expired ones are dropped.
const FAILS_KEPT: usize = 1024;
/// See [`FAILS`].
pub const COOLING: Duration = Duration::from_secs(600);
/// What the render sink holds back before it writes to the file (and moves the high-water mark).
const FLUSH: usize = 64 << 10;

/// The most one read returns (see [`Cache::read`]): well above the kernel's and NFS's read sizes.
pub const MAX_READ: u64 = 16 << 20;

/// The cache's byte limits.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// The most the finished files may take, and the largest file that is served.
    pub cap: u64,
    /// The free space the cache's file system keeps after a render's file is counted.
    pub min_free: u64,
    /// How long a started render goes on with nobody reading from it.
    pub idle: Duration,
    /// How long a render with nobody reading from it keeps its slot against a reader that waits for
    /// one: a listener whose render is ahead of them reads in bursts, and must not lose it to a scan.
    pub grace: Duration,
}

/// How long a started render goes on with nobody reading from it (see the module documentation).
pub const IDLE: Duration = Duration::from_secs(30);

/// How long a render with nobody reading from it keeps its slot against a waiting reader. Well under
/// [`IDLE`]; a player that reads at least this often is never preempted.
pub const GRACE: Duration = Duration::from_secs(5);

impl Limits {
    /// The limits with the default idle time.
    pub const fn new(cap: u64, min_free: u64) -> Limits {
        Limits { cap, min_free, idle: IDLE, grace: GRACE }
    }

    /// The same with another idle time (tests).
    #[must_use]
    pub const fn with_idle(mut self, idle: Duration) -> Limits {
        self.idle = idle;
        self
    }

    /// The same with another grace time (tests).
    #[must_use]
    pub const fn with_grace(mut self, grace: Duration) -> Limits {
        self.grace = grace;
        self
    }
}

/// What the cache has done since it was opened, and what it holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Renders started (a thread was given).
    pub started: u64,
    /// Renders that finished and were kept.
    pub finished: u64,
    /// Renders that failed (not counting the ones cancelled).
    pub failed: u64,
    /// Queued renders dropped because nobody waited for them any more.
    pub dropped_unwanted: u64,
    /// Started renders cancelled because nobody had read from them for `idle`.
    pub cancelled_idle: u64,
    /// Started renders cancelled, with nobody reading from them, because a reader was waiting for
    /// their slot.
    pub preempted: u64,
    /// Kept files verified against their stored digest (once per file per run).
    pub verified: u64,
    /// Render threads not yet joined (the running ones and the finished ones not yet reaped).
    pub threads_held: usize,
}

/// Why a read of a view file failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The render did not get as far as the read needs within the wait: it is queued behind
    /// other renders or too slow. (EIO, "busy".)
    Timeout,
    /// The render failed; the message names the cause.
    Render(String),
    /// The file failed too often lately and is not tried again yet.
    Cooling(String),
    /// A limit: the file is larger than the cache, or there is not the room to render it.
    Refused(String),
    /// The cache itself failed (disk, folder).
    Cache(String),
    /// The cache is shutting down.
    Closed,
    /// Internal: the entry went away under the read (dropped, abandoned or failed verification);
    /// the read asks again. Never returned by [`Cache::read`].
    Retry,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Timeout => write!(f, "the render is not far enough along (busy or too slow)"),
            Error::Render(s) => write!(f, "the render failed: {s}"),
            Error::Cooling(s) => write!(f, "not tried again yet: {s}"),
            Error::Refused(s) => write!(f, "refused: {s}"),
            Error::Cache(s) => write!(f, "cache: {s}"),
            Error::Closed => write!(f, "shutting down"),
            Error::Retry => write!(f, "try again"),
        }
    }
}

impl std::error::Error for Error {}

/// A seekable writer for a render.
pub trait WriteSeek: Write + Seek {}
impl<T: Write + Seek> WriteSeek for T {}

/// One view file: what to render and what it will be.
#[derive(Clone, Debug)]
pub struct View {
    /// The cache key: a hash of everything the bytes depend on (see [`super::key`]). 64 hex digits.
    pub key: String,
    /// For log lines: the file's path in the mount.
    pub name: String,
    pub plan: Arc<Plan>,
    /// The track's plain DSF, which the engine renders from (`None` in tests of the cache).
    pub source: Option<Arc<crate::track::TrackFile>>,
}

/// What renders a view into a sink: the engine in production, a fake in tests.
pub trait Renderer: Send + Sync + 'static {
    /// Renders `view` into `sink`; `progress(done, total)` returns `false` to cancel.
    fn render(
        &self,
        view: &View,
        sink: &mut dyn WriteSeek,
        progress: &mut dyn FnMut(u64, u64) -> bool,
    ) -> Result<String, RenderError>;
}

/// Where a file is.
enum Stage {
    /// Waiting for a render slot.
    Queued,
    /// A kept file from an earlier run is being checked against its digest.
    Verifying,
    /// Rendering; bytes `[0, hw)` of the file are in the cache file.
    Rendering { hw: u64 },
    /// Complete and checked.
    Done,
    /// Failed (or dropped, or abandoned): why.
    Failed(Error),
}

struct Entry {
    key: String,
    size: u64,
    view: View,
    /// Reads the cache file (the same file the render writes, and then the finished one).
    file: Mutex<Option<Arc<File>>>,
    stage: Mutex<Stage>,
    changed: Condvar,
    /// Cancelled by a close.
    cancel: AtomicBool,
    /// Cancelled because nobody was reading from it: 0 no, 1 idle too long, 2 a reader needs the slot.
    abandoned: AtomicU8,
    /// Reads in progress that need this file ([`Want`]).
    waiters: AtomicUsize,
    /// When a read last needed it.
    wanted: Mutex<Instant>,
}

/// A read's claim on a file: while it exists the file's render is wanted. Made under the state lock
/// (so the scheduler never sees an entry with a reader that has not been counted yet).
struct Want {
    entry: Arc<Entry>,
    cache: Cache,
}

impl Want {
    fn new(cache: &Cache, entry: Arc<Entry>) -> Want {
        entry.waiters.fetch_add(1, Ordering::SeqCst);
        *lock(&entry.wanted) = Instant::now();
        Want { entry, cache: cache.clone() }
    }
}

impl Drop for Want {
    fn drop(&mut self) {
        *lock(&self.entry.wanted) = Instant::now();
        if self.entry.waiters.fetch_sub(1, Ordering::SeqCst) != 1 {
            return;
        }
        // The last reader of a render still waiting in line is gone: it leaves the line now, and does
        // not sit in memory (holding its tag) until a slot frees. A reader that arrived meanwhile
        // (counted under the state lock) keeps it.
        let mut st = lock(&self.cache.0.state);
        if self.entry.waiters.load(Ordering::SeqCst) == 0 && matches!(*lock(&self.entry.stage), Stage::Queued)
        {
            if let Some(i) = st.queue.iter().position(|e| Arc::ptr_eq(e, &self.entry)) {
                st.queue.remove(i);
                st.stats.dropped_unwanted += 1;
                self.cache.abort_queued(&mut st, &self.entry, Error::Retry);
            }
        }
    }
}

struct State {
    entries: HashMap<String, Arc<Entry>>,
    /// Finished files, least recently used first: `(key, size)`.
    lru: VecDeque<(String, u64)>,
    queue: VecDeque<Arc<Entry>>,
    running: usize,
    /// Bytes held by finished files.
    used: u64,
    /// Bytes of the files being rendered: reserved on disk.
    pending: u64,
    fails: HashMap<String, Vec<Instant>>,
    threads: Vec<std::thread::JoinHandle<()>>,
    stats: Stats,
}

struct Inner {
    dir: CacheDir,
    limits: Limits,
    wait: Duration,
    slots: usize,
    renderer: Arc<dyn Renderer>,
    closing: AtomicBool,
    /// Held for the whole of [`Cache::close`]: a second close waits for the first, which has taken the
    /// render threads and is still joining them, instead of returning at once with them running.
    closer: Mutex<()>,
    state: Mutex<State>,
    /// Tests only: the next thread start fails.
    #[cfg(test)]
    fail_spawn: AtomicBool,
}

/// The cache.
#[derive(Clone)]
pub struct Cache(Arc<Inner>);

impl std::fmt::Debug for Cache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Cache({:?})", self.0.limits)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn fname(key: &str, suffix: &str) -> String {
    // The keys are made by `super::key` and checked on the way in (`Cache::read`).
    cachefs::name(key, suffix).unwrap_or_else(|_| format!("invalid.{suffix}"))
}

/// The SHA-256 of the first `len` bytes of `file`, in hex.
fn digest(file: &File, len: u64) -> io::Result<String> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut at = 0u64;
    while at < len {
        let want = ((len - at) as usize).min(buf.len());
        let n = read_at(file, &mut buf[..want], at)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the cache file is shorter than its size",
            ));
        }
        h.update(&buf[..n]);
        at += n as u64;
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

impl Cache {
    /// Opens the cache in `dir` (created with mode 0700; refused unless it is a directory owned by
    /// this user that nobody else can enter): removes every unfinished file and every file without
    /// its partner, adopts the finished ones (oldest first in the LRU order), logs what is not the
    /// cache's and leaves it alone, and starts no render.
    pub fn open(
        dir: &Path,
        limits: Limits,
        wait: Duration,
        slots: usize,
        renderer: Arc<dyn Renderer>,
    ) -> io::Result<Cache> {
        let dir = CacheDir::open(dir, true)?;
        let (found, foreign) = dir.list()?;
        for f in &foreign {
            log::warn!("upsample cache: {:?}: {}: left alone", f.name, f.why);
        }
        let mut st = State {
            entries: HashMap::new(),
            lru: VecDeque::new(),
            queue: VecDeque::new(),
            running: 0,
            used: 0,
            pending: 0,
            fails: HashMap::new(),
            threads: Vec::new(),
            stats: Stats::default(),
        };
        let mut data: Vec<_> = Vec::new();
        for f in &found {
            let drop_it = match f.suffix {
                PART => true,
                DATA => !found.iter().any(|s| s.key == f.key && s.suffix == SUM),
                _ => !found.iter().any(|s| s.key == f.key && s.suffix == DATA),
            };
            if drop_it {
                if let Err(e) = dir.remove(&fname(&f.key, f.suffix)) {
                    log::warn!("upsample cache: {}.{}: not removed: {e}", f.key, f.suffix);
                }
            } else if f.suffix == DATA {
                data.push(f.clone());
            }
        }
        data.sort_by_key(|f| (f.mtime, f.key.clone()));
        for f in data {
            st.used += f.size;
            st.lru.push_back((f.key, f.size));
        }
        Ok(Cache(Arc::new(Inner {
            dir,
            limits,
            wait,
            slots: slots.max(1),
            renderer,
            closing: AtomicBool::new(false),
            closer: Mutex::new(()),
            state: Mutex::new(st),
            #[cfg(test)]
            fail_spawn: AtomicBool::new(false),
        })))
    }

    /// Bytes available on the cache's file system.
    pub fn free_bytes(&self) -> io::Result<u64> {
        self.0.dir.free_bytes()
    }

    /// Bytes of the cache's finished files and of the files reserved for renders.
    pub fn used(&self) -> u64 {
        let st = lock(&self.0.state);
        st.used + st.pending
    }

    /// What the cache has done, and how many render threads it still holds.
    pub fn stats(&self) -> Stats {
        let st = lock(&self.0.state);
        Stats { threads_held: st.threads.len(), ..st.stats }
    }

    /// Stops every render and waits for the threads; what was not finished is removed.
    pub fn close(&self) {
        self.0.closing.store(true, Ordering::SeqCst);
        // Another close (the signal's deadline and the end of the session can come together) may be
        // joining the threads: wait for it, so that on return nothing runs and nothing is left on disk.
        let _closing = lock(&self.0.closer);
        let threads = {
            let mut st = lock(&self.0.state);
            for e in st.entries.values() {
                e.cancel.store(true, Ordering::SeqCst);
                e.changed.notify_all();
            }
            std::mem::take(&mut st.threads)
        };
        for t in threads {
            let _ = t.join();
        }
    }

    /// Bytes `[offset, offset + len)` of `view`'s file (fewer at its end). Header and tag come
    /// from the plan; audio starts the render if needed and waits for it.
    pub fn read(&self, view: &View, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        self.read_into(view, offset, len, &mut out)?;
        Ok(out)
    }

    /// [`Cache::read`] into `out`, whose allocation is reused (cleared first): a caller that reads over and
    /// over keeps one buffer instead of allocating up to 1 MiB for each read.
    pub fn read_into(&self, view: &View, offset: u64, len: u64, out: &mut Vec<u8>) -> Result<(), Error> {
        out.clear();
        let plan = &view.plan;
        if offset >= plan.size || len == 0 {
            return Ok(());
        }
        // What one read may allocate and return is capped: a request is at most the kernel's read size
        // (1 MiB for FUSE) or the protocol's (NFS), never what a hostile client asks for, so the buffer is
        // sized from this and the data actually present, never from the request alone.
        let len = len.min(MAX_READ);
        let end = offset.saturating_add(len).min(plan.size);
        out.resize((end - offset) as usize, 0);
        // The header and the tag are precomputed; only [HEADER_LEN, data_end) needs the file.
        tag_bytes::put(out, offset, &plan.header, 0);
        plan.tag.put(out, offset, plan.data_end);
        let (a, b) = (offset.max(HEADER_LEN), end.min(plan.data_end));
        if a < b {
            // The entry can go away under a read (dropped, abandoned, failed verification): ask again.
            let mut tries = 0;
            let (want, file) = loop {
                let want = self.entry(view)?;
                match self.wait_for(&want.entry, b) {
                    Ok(file) => break (want, file),
                    Err(Error::Retry) if tries < 3 => tries += 1,
                    Err(Error::Retry) => return Err(Error::Cache("the file kept going away".into())),
                    Err(e) => return Err(e),
                }
            };
            read_exact_at(&file, &mut out[(a - offset) as usize..(b - offset) as usize], a)
                .map_err(|e| Error::Cache(format!("read {}: {e}", want.entry.key)))?;
            self.touch(&want.entry.key);
        }
        Ok(())
    }

    /// Moves a finished file to the most recently used end.
    fn touch(&self, key: &str) {
        let mut st = lock(&self.0.state);
        if let Some(i) = st.lru.iter().position(|(k, _)| k == key) {
            if let Some(x) = st.lru.remove(i) {
                st.lru.push_back(x);
            }
        }
    }

    /// Removes a finished file and its digest (what is not a regular file of ours is not touched).
    fn drop_files(&self, key: &str) {
        for suffix in [DATA, SUM, PART] {
            match self.0.dir.remove(&fname(key, suffix)) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => log::warn!("upsample cache: {key}.{suffix}: not removed: {e}"),
            }
        }
    }

    /// A finished file kept from an earlier run, checked: its size, and its content against the
    /// digest stored with it. Opens it for reading.
    fn verify(&self, key: &str, size: u64) -> Result<Arc<File>, String> {
        let file = self.0.dir.open_read(&fname(key, DATA)).map_err(|e| e.to_string())?;
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        if len != size {
            return Err(format!("it is {len} bytes, not {size}"));
        }
        let sum = self.0.dir.open_read(&fname(key, SUM)).map_err(|e| e.to_string())?;
        let mut stored = [0u8; 65];
        let n = read_at(&sum, &mut stored, 0).map_err(|e| e.to_string())?;
        let stored =
            std::str::from_utf8(&stored[..n]).map_err(|_| "the stored digest is not text".to_owned())?.trim();
        let have = digest(&file, size).map_err(|e| e.to_string())?;
        if have != stored {
            return Err(format!("its digest {have} is not the stored {stored}"));
        }
        Ok(Arc::new(file))
    }

    /// The entry of `view` (counted as wanted), made (and queued) if there is none. A finished file
    /// from an earlier run is verified once, here: the thread that finds it first checks it and the
    /// others wait for that check.
    fn entry(&self, view: &View) -> Result<Want, Error> {
        if !cachefs::is_key(&view.key) {
            return Err(Error::Cache("not a cache key".into()));
        }
        let size = view.plan.size;
        let mut st = lock(&self.0.state);
        if self.0.closing.load(Ordering::SeqCst) {
            return Err(Error::Closed);
        }
        if let Some(e) = st.entries.get(&view.key) {
            return Ok(Want::new(self, e.clone()));
        }
        // Cooling off after repeated failures.
        let now = Instant::now();
        if let Some(f) = st.fails.get_mut(&view.key) {
            f.retain(|t| now.duration_since(*t) < COOLING);
            if f.len() >= FAILS {
                return Err(Error::Cooling(format!(
                    "{} failed {} times in the last {} s",
                    view.name,
                    f.len(),
                    COOLING.as_secs()
                )));
            }
        }
        if size > self.0.limits.cap {
            return Err(Error::Refused(format!(
                "{} would be {size} bytes, more than the cache's {} bytes",
                view.name, self.0.limits.cap
            )));
        }
        let entry = self.new_entry(view);
        let want = Want::new(self, entry.clone());
        let kept = st.lru.iter().any(|(k, s)| *k == view.key && *s == size);
        if st.lru.iter().any(|(k, s)| *k == view.key && *s != size) {
            // A finished file of the wrong size is stale.
            if let Some(i) = st.lru.iter().position(|(k, _)| *k == view.key) {
                if let Some((_, s)) = st.lru.remove(i) {
                    st.used = st.used.saturating_sub(s);
                }
            }
            self.drop_files(&view.key);
        }
        st.entries.insert(view.key.clone(), entry.clone());
        if kept {
            // One check for everyone: the others find this entry and wait for it.
            *lock(&entry.stage) = Stage::Verifying;
            drop(st);
            log::debug!("upsample cache: {}: kept from an earlier run, checking its digest", view.name);
            let verified = self.verify(&view.key, size);
            let mut st = lock(&self.0.state);
            st.stats.verified += 1;
            match verified {
                Ok(file) => {
                    *lock(&entry.file) = Some(file);
                    *lock(&entry.stage) = Stage::Done;
                    entry.changed.notify_all();
                    return Ok(want);
                }
                Err(why) => {
                    log::error!("upsample cache: {}: {why}: dropped, rendered again", view.name);
                    if let Some(i) = st.lru.iter().position(|(k, _)| *k == view.key) {
                        if let Some((_, s)) = st.lru.remove(i) {
                            st.used = st.used.saturating_sub(s);
                        }
                    }
                    self.drop_files(&view.key);
                    if st.entries.get(&view.key).is_some_and(|e| Arc::ptr_eq(e, &entry)) {
                        st.entries.remove(&view.key);
                    }
                    *lock(&entry.stage) = Stage::Failed(Error::Retry);
                    entry.changed.notify_all();
                    drop(st);
                    drop(want);
                    return self.entry(view);
                }
            }
        }
        // To be rendered: it waits in line; its files are made, and its room found, when it starts.
        st.queue.push_back(entry);
        self.start_ready(&mut st);
        Ok(want)
    }

    fn new_entry(&self, view: &View) -> Arc<Entry> {
        Arc::new(Entry {
            key: view.key.clone(),
            size: view.plan.size,
            view: view.clone(),
            file: Mutex::new(None),
            stage: Mutex::new(Stage::Queued),
            changed: Condvar::new(),
            cancel: AtomicBool::new(false),
            abandoned: AtomicU8::new(0),
            waiters: AtomicUsize::new(0),
            wanted: Mutex::new(Instant::now()),
        })
    }

    /// Makes room for a file of `size`: finished files go, least recently used first, until the
    /// cap and the free space allow it (what the running renders have still to write counts as
    /// taken). Refuses, at once, when they cannot. A file evicted while a reader still has it open
    /// stays on disk until that reader is done: the free-space check is on the real disk, so it
    /// counts it; the cap counts kept files only.
    fn make_room(&self, st: &mut State, size: u64, name: &str) -> Result<(), Error> {
        let limits = self.0.limits;
        loop {
            let free = self.0.dir.free_bytes().map_err(|e| Error::Cache(format!("free space: {e}")))?;
            let over_cap = st.used + st.pending + size > limits.cap;
            let low = free < st.pending.saturating_add(size).saturating_add(limits.min_free);
            if !over_cap && !low {
                return Ok(());
            }
            let Some((k, s)) = st.lru.pop_front() else {
                return Err(Error::Refused(if over_cap {
                    format!(
                        "{name}: no room in the cache ({} of {} bytes are taken by renders)",
                        st.pending, limits.cap
                    )
                } else {
                    format!(
                        "{name}: it would leave less than {} bytes free ({free} are free now)",
                        limits.min_free
                    )
                }));
            };
            st.entries.remove(&k);
            self.drop_files(&k);
            st.used = st.used.saturating_sub(s);
        }
    }

    /// Joins the render threads that have finished (their stacks go back), so that a daemon that
    /// runs for months does not hold a dead thread for every render it ever made.
    fn reap(st: &mut State) {
        let mut i = 0;
        while i < st.threads.len() {
            if st.threads[i].is_finished() {
                let _ = st.threads.swap_remove(i).join();
            } else {
                i += 1;
            }
        }
    }

    /// Whether a read is waiting in the queue for a render slot (looked at without waiting for the
    /// state lock: if it is busy the answer is "no" this time and asked again at the next chunk).
    fn reader_waits_for_a_slot(&self) -> bool {
        self.0.state.try_lock().is_ok_and(|st| st.queue.iter().any(|e| e.waiters.load(Ordering::SeqCst) > 0))
    }

    /// Fails an entry that never started (or could not): its waiters get `why`.
    fn abort_queued(&self, st: &mut State, entry: &Arc<Entry>, why: Error) {
        if st.entries.get(&entry.key).is_some_and(|e| Arc::ptr_eq(e, entry)) {
            st.entries.remove(&entry.key);
        }
        *lock(&entry.stage) = Stage::Failed(why);
        entry.changed.notify_all();
    }

    /// Starts queued renders while slots are free. A queued render nobody waits for any more is
    /// dropped, not started; the files of one that starts are made here.
    fn start_ready(&self, st: &mut State) {
        Self::reap(st);
        while st.running < self.0.slots {
            let Some(entry) = st.queue.pop_front() else { break };
            if entry.waiters.load(Ordering::SeqCst) == 0 {
                st.stats.dropped_unwanted += 1;
                log::debug!("upsample: {}: dropped, nobody is waiting for it", entry.view.name);
                self.abort_queued(st, &entry, Error::Retry);
                continue;
            }
            if let Err(e) = self.make_room(st, entry.size, &entry.view.name) {
                self.abort_queued(st, &entry, e);
                continue;
            }
            let part = fname(&entry.key, PART);
            let made = match self.0.dir.create(&part) {
                Ok(x) => Ok(x),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    // A leftover of ours is replaced; anything else in its place is refused, not followed.
                    self.0.dir.remove(&part).and_then(|()| self.0.dir.create(&part))
                }
                Err(e) => Err(e),
            };
            let (writer, reader) = match made {
                Ok(x) => x,
                Err(e) => {
                    st.stats.failed += 1;
                    st.fails.entry(entry.key.clone()).or_default().push(Instant::now());
                    log::error!("upsample: {}: {part}: {e}", entry.view.name);
                    self.abort_queued(st, &entry, Error::Cache(format!("{part}: {e}")));
                    continue;
                }
            };
            *lock(&entry.file) = Some(Arc::new(reader));
            st.pending += entry.size;
            st.running += 1;
            let me = self.clone();
            let e2 = entry.clone();
            let view = entry.view.clone();
            #[cfg(test)]
            let started = if self.0.fail_spawn.swap(false, Ordering::SeqCst) {
                Err(io::Error::other("injected"))
            } else {
                std::thread::Builder::new()
                    .name("sacdfs-upsample".to_owned())
                    .spawn(move || me.run(e2, view, writer))
            };
            #[cfg(not(test))]
            let started = std::thread::Builder::new()
                .name("sacdfs-upsample".to_owned())
                .spawn(move || me.run(e2, view, writer));
            match started {
                Ok(h) => {
                    st.stats.started += 1;
                    st.threads.push(h);
                }
                Err(e) => {
                    // The waiters are told, now, and nothing is kept (the closure, and with it the writer,
                    // went with the failed spawn; the unfinished file is removed here).
                    st.running -= 1;
                    st.pending = st.pending.saturating_sub(entry.size);
                    st.stats.failed += 1;
                    log::error!("upsample: {}: cannot start a render thread: {e}", entry.view.name);
                    self.drop_files(&entry.key);
                    self.abort_queued(
                        st,
                        &entry,
                        Error::Render(format!("cannot start a render thread: {e}")),
                    );
                }
            }
        }
    }

    /// A render thread: renders, checks, digests, syncs, publishes.
    fn run(&self, entry: Arc<Entry>, view: View, writer: File) {
        *lock(&entry.stage) = Stage::Rendering { hw: 0 };
        entry.changed.notify_all();
        log::debug!("upsample: rendering {} ({} bytes)", entry.view.name, entry.size);
        let mut sink =
            CacheSink { file: writer, pos: 0, buf: Vec::new(), buf_start: 0, hw: 0, entry: entry.clone() };
        let closing = &self.0.closing;
        let (idle, grace) = (self.0.limits.idle, self.0.limits.grace);
        let started = Instant::now();
        let mut progress = |_d: u64, _t: u64| {
            if closing.load(Ordering::SeqCst) || entry.cancel.load(Ordering::SeqCst) {
                return false;
            }
            // Nobody reading from it: judged by TIME, not by the instant (a player whose render is
            // ahead of it reads in bursts and is between reads at most progress reports). It keeps its
            // slot for `grace` against a reader that waits for one, and goes on for `idle` otherwise.
            if entry.waiters.load(Ordering::SeqCst) == 0 {
                let silent = lock(&entry.wanted).elapsed();
                if silent > grace && self.reader_waits_for_a_slot() {
                    entry.abandoned.store(2, Ordering::SeqCst);
                    return false;
                }
                if silent > idle {
                    entry.abandoned.store(1, Ordering::SeqCst);
                    return false;
                }
            }
            true
        };
        let result = self.0.renderer.render(&view, &mut sink, &mut progress).and_then(|info| {
            sink.flush_all().map_err(|e| RenderError::Source(format!("cache write: {e}")))?;
            Ok(info)
        });
        let result = result.map_err(|e| e.to_string()).and_then(|info| {
            // Complete or absent: checked, digested, on disk, and only then named.
            self.check(&entry)?;
            sink.file.sync_all().map_err(|e| format!("sync: {e}"))?;
            let sum = self.write_sum(&entry)?;
            Ok((info, sum))
        });
        let mut st = lock(&self.0.state);
        st.running -= 1;
        st.pending = st.pending.saturating_sub(entry.size);
        match result {
            Ok((info, _sum)) => {
                let published = self
                    .0
                    .dir
                    .replaceable(&fname(&entry.key, DATA))
                    .and_then(|()| self.0.dir.rename(&fname(&entry.key, PART), &fname(&entry.key, DATA)))
                    .and_then(|()| self.0.dir.sync());
                if let Err(e) = published {
                    self.fail(&mut st, &entry, format!("publish: {e}"));
                } else {
                    log::info!(
                        "upsample: {} done in {:.1} s ({} bytes){}",
                        entry.view.name,
                        started.elapsed().as_secs_f64(),
                        entry.size,
                        if info.is_empty() { String::new() } else { format!(": {info}") }
                    );
                    st.stats.finished += 1;
                    st.used += entry.size;
                    st.lru.push_back((entry.key.clone(), entry.size));
                    // Over the cap: the least recently used finished files go, never this one.
                    while st.used + st.pending > self.0.limits.cap && st.lru.len() > 1 {
                        let Some((k, s)) = st.lru.pop_front() else { break };
                        st.entries.remove(&k);
                        self.drop_files(&k);
                        st.used = st.used.saturating_sub(s);
                    }
                    *lock(&entry.stage) = Stage::Done;
                }
            }
            Err(msg) => self.fail(&mut st, &entry, msg),
        }
        entry.changed.notify_all();
        self.start_ready(&mut st);
    }

    /// The finished file is what the plan said: its size, its header, its tag.
    fn check(&self, entry: &Entry) -> Result<(), String> {
        let file = lock(&entry.file).clone().ok_or("no cache file")?;
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        if len != entry.size {
            return Err(format!("the render is {len} bytes, the plan said {} (a bug)", entry.size));
        }
        let mut head = [0u8; 92];
        read_exact_at(&file, &mut head, 0).map_err(|e| e.to_string())?;
        if head != entry.view.plan.header {
            return Err("the rendered header differs from the plan's (a bug)".into());
        }
        let mut tag = vec![0u8; entry.view.plan.tag.len()];
        read_exact_at(&file, &mut tag, entry.view.plan.data_end).map_err(|e| e.to_string())?;
        if entry.view.plan.tag.slice(0..tag.len())[..] != tag[..] {
            return Err("the rendered tag differs from the plan's (a bug)".into());
        }
        Ok(())
    }

    /// Writes `KEY.sum`: the SHA-256 of the finished file, read back from the cache file.
    fn write_sum(&self, entry: &Entry) -> Result<String, String> {
        let file = lock(&entry.file).clone().ok_or("no cache file")?;
        let sum = digest(&file, entry.size).map_err(|e| format!("digest: {e}"))?;
        let name = fname(&entry.key, SUM);
        let (mut w, _) = match self.0.dir.create(&name) {
            Ok(x) => x,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                self.0.dir.remove(&name).map_err(|e| format!("{name}: {e}"))?;
                self.0.dir.create(&name).map_err(|e| format!("{name}: {e}"))?
            }
            Err(e) => return Err(format!("{name}: {e}")),
        };
        w.write_all(format!("{sum}\n").as_bytes()).map_err(|e| format!("{name}: {e}"))?;
        w.sync_all().map_err(|e| format!("{name}: {e}"))?;
        Ok(sum)
    }

    fn fail(&self, st: &mut State, entry: &Arc<Entry>, msg: String) {
        let cancelled = entry.cancel.load(Ordering::SeqCst) || self.0.closing.load(Ordering::SeqCst);
        let abandoned = entry.abandoned.load(Ordering::SeqCst);
        let why = if cancelled {
            log::debug!("upsample: {} cancelled", entry.view.name);
            Error::Closed
        } else if abandoned != 0 {
            if abandoned == 2 {
                st.stats.preempted += 1;
                log::debug!(
                    "upsample: {}: cancelled, nobody was reading from it and another read needs the slot",
                    entry.view.name
                );
            } else {
                st.stats.cancelled_idle += 1;
                log::info!(
                    "upsample: {}: cancelled, nobody has read from it for {} s",
                    entry.view.name,
                    self.0.limits.idle.as_secs()
                );
            }
            Error::Retry
        } else {
            st.stats.failed += 1;
            log::error!("upsample: {}: {msg}", entry.view.name);
            // The history of failures holds only the last COOLING of them: expired entries go when it gets
            // large, so a library of many failing files cannot grow it without bound.
            if st.fails.len() > FAILS_KEPT {
                st.fails.retain(|_, v| v.iter().any(|t| t.elapsed() < COOLING));
            }
            st.fails.entry(entry.key.clone()).or_default().push(Instant::now());
            Error::Render(msg)
        };
        self.drop_files(&entry.key);
        if st.entries.get(&entry.key).is_some_and(|e| Arc::ptr_eq(e, entry)) {
            st.entries.remove(&entry.key);
        }
        *lock(&entry.stage) = Stage::Failed(why);
    }

    /// Waits until bytes `[0, need)` of the entry's file are there; returns the file to read.
    fn wait_for(&self, entry: &Arc<Entry>, need: u64) -> Result<Arc<File>, Error> {
        let deadline = Instant::now() + self.0.wait;
        let mut stage = lock(&entry.stage);
        loop {
            match &*stage {
                Stage::Done => break,
                Stage::Rendering { hw } if *hw >= need => break,
                Stage::Failed(e) => return Err(e.clone()),
                _ => {}
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(Error::Timeout);
            }
            *lock(&entry.wanted) = now;
            stage = entry
                .changed
                .wait_timeout(stage, deadline - now)
                .map(|(g, _)| g)
                .unwrap_or_else(|e| e.into_inner().0);
        }
        drop(stage);
        lock(&entry.file).clone().ok_or_else(|| Error::Cache("no cache file".into()))
    }
}

/// The render's sink: a file written in order, in pieces of at least [`FLUSH`], moving the entry's
/// high-water mark as bytes reach the file.
struct CacheSink {
    file: File,
    pos: u64,
    buf: Vec<u8>,
    buf_start: u64,
    hw: u64,
    entry: Arc<Entry>,
}

impl CacheSink {
    fn flush_all(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        write_all_at(&self.file, &self.buf, self.buf_start)?;
        let end = self.buf_start + self.buf.len() as u64;
        // Only a write that continues what is there moves the mark (the header patch at the end
        // rewrites the first bytes and moves nothing).
        if self.buf_start <= self.hw && end > self.hw {
            self.hw = end;
            *lock(&self.entry.stage) = Stage::Rendering { hw: end };
            self.entry.changed.notify_all();
        }
        self.buf.clear();
        Ok(())
    }
}

impl Write for CacheSink {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.buf.is_empty() {
            self.buf_start = self.pos;
        } else if self.pos != self.buf_start + self.buf.len() as u64 {
            self.flush_all()?;
            self.buf_start = self.pos;
        }
        self.buf.extend_from_slice(data);
        self.pos += data.len() as u64;
        if self.buf.len() >= FLUSH {
            self.flush_all()?;
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_all()
    }
}

impl Seek for CacheSink {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.flush_all()?;
        let end = self.hw.max(self.pos);
        self.pos = match to {
            SeekFrom::Start(p) => p,
            SeekFrom::End(d) => end
                .checked_add_signed(d)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek"))?,
            SeekFrom::Current(d) => self
                .pos
                .checked_add_signed(d)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek"))?,
        };
        Ok(self.pos)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    const STEP: u64 = 32 << 10;

    /// A temporary folder only this user can enter: the cache refuses any other.
    fn private_dir() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::set_permissions(d.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        d
    }

    /// The i-th byte of a fake file.
    fn byte(key: &str, i: u64) -> u8 {
        ((i.wrapping_mul(2_654_435_761) >> 7) as u8) ^ key.as_bytes()[0]
    }

    fn plan(steps: u64, tag: usize) -> Plan {
        let data_len = steps * STEP;
        let data_end = HEADER_LEN + data_len;
        let mut header = [0u8; 92];
        for (i, b) in header.iter_mut().enumerate() {
            *b = 0xA0 ^ i as u8;
        }
        Plan {
            mult: 128,
            channels: 2,
            in_samples: 0,
            out_samples: 0,
            header,
            tag: (0..tag).map(|i| 0x50 ^ i as u8).collect::<Vec<u8>>().into(),
            size: data_end + tag as u64,
            data_end,
        }
    }

    fn view(key: &str, steps: u64) -> View {
        let hex: String = key.bytes().map(|b| format!("{b:02x}")).collect();
        View {
            key: format!("{hex}{}", "0".repeat(64 - hex.len())),
            name: format!("test/{key}.dsf"),
            plan: Arc::new(plan(steps, 100)),
            source: None,
        }
    }

    /// The whole fake file of `view`.
    fn expected(v: &View) -> Vec<u8> {
        let mut out = v.plan.header.to_vec();
        out.extend((92..v.plan.data_end).map(|i| byte(&v.key, i)));
        out.extend_from_slice(&v.plan.tag.to_vec());
        out
    }

    #[derive(Default)]
    struct Fake {
        started: AtomicUsize,
        finished: AtomicUsize,
        /// Steps (of STEP bytes) the render may write; `u64::MAX` = all.
        allowed: Mutex<u64>,
        fail_at: Mutex<Option<u64>>,
        wrong_size: AtomicBool,
        /// The offset of one byte the render writes wrong at its end; the size stays right.
        spoil: Mutex<Option<u64>>,
        /// Time each step of a render takes (a render that is not instant).
        step_sleep: Mutex<Duration>,
        /// How many times each file was started.
        by_key: Mutex<std::collections::HashMap<String, usize>>,
    }

    impl Fake {
        fn open() -> Arc<Fake> {
            let f = Arc::new(Fake::default());
            *f.allowed.lock().unwrap() = u64::MAX;
            f
        }
        fn gated() -> Arc<Fake> {
            Arc::new(Fake::default())
        }
        fn allow(&self, n: u64) {
            *self.allowed.lock().unwrap() = n;
        }
        /// Waits until a render runs. A slot is given at once, but the render's thread may be scheduled
        /// later than a short wait of the cache lasts, so a test that counts starts waits here first.
        fn wait_started(&self) {
            let t = Instant::now();
            while self.started.load(Ordering::SeqCst) < 1 {
                assert!(t.elapsed() < Duration::from_secs(60), "no render started");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    impl Renderer for Fake {
        fn render(
            &self,
            v: &View,
            sink: &mut dyn WriteSeek,
            progress: &mut dyn FnMut(u64, u64) -> bool,
        ) -> Result<String, RenderError> {
            self.started.fetch_add(1, Ordering::SeqCst);
            *self.by_key.lock().unwrap().entry(v.key.clone()).or_default() += 1;
            let w = |e: io::Error| RenderError::Source(e.to_string());
            sink.write_all(&[0u8; 92]).map_err(w)?;
            let steps = (v.plan.data_end - 92) / STEP;
            for k in 0..steps {
                while k >= *self.allowed.lock().unwrap() {
                    if !progress(k, steps) {
                        return Err(RenderError::Cancelled);
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                if !progress(k, steps) {
                    return Err(RenderError::Cancelled);
                }
                std::thread::sleep(*self.step_sleep.lock().unwrap());
                if *self.fail_at.lock().unwrap() == Some(k) {
                    return Err(RenderError::Source("boom".into()));
                }
                let block: Vec<u8> = (0..STEP).map(|i| byte(&v.key, 92 + k * STEP + i)).collect();
                sink.write_all(&block).map_err(w)?;
            }
            sink.write_all(&v.plan.tag.to_vec()).map_err(w)?;
            if self.wrong_size.load(Ordering::SeqCst) {
                sink.write_all(b"x").map_err(w)?;
            }
            sink.seek(SeekFrom::Start(0)).map_err(w)?;
            sink.write_all(&v.plan.header).map_err(w)?;
            if let Some(at) = *self.spoil.lock().unwrap() {
                sink.seek(SeekFrom::Start(at)).map_err(w)?;
                sink.write_all(&[!expected(v)[at as usize]]).map_err(w)?;
            }
            sink.seek(SeekFrom::End(0)).map_err(w)?;
            self.finished.fetch_add(1, Ordering::SeqCst);
            Ok(String::new())
        }
    }

    fn cache(dir: &Path, cap: u64, wait_ms: u64, slots: usize, f: &Arc<Fake>) -> Cache {
        Cache::open(dir, Limits::new(cap, 0), Duration::from_millis(wait_ms), slots, f.clone()).unwrap()
    }

    /// Runs `f` again while it times out, for at most a minute: a read that must succeed does not depend on the
    /// speed of the host, which a short wait of the cache would (the tests that expect the wait to run out
    /// use their short wait for that, and this for the reads after it).
    fn patient<T>(mut f: impl FnMut() -> Result<T, Error>) -> Result<T, Error> {
        let t = Instant::now();
        loop {
            match f() {
                Err(Error::Timeout) if t.elapsed() < Duration::from_secs(60) => {}
                r => return r,
            }
        }
    }

    fn read_all(c: &Cache, v: &View, chunk: u64) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        while (out.len() as u64) < v.plan.size {
            let d = c.read(v, out.len() as u64, chunk)?;
            assert!(!d.is_empty());
            out.extend_from_slice(&d);
        }
        Ok(out)
    }

    /// Waits (a read can be served the last byte just before the render thread renames the file)
    /// until `n` finished files and no unfinished one are in `dir`.
    fn settle(dir: &Path, n: usize) {
        let t = Instant::now();
        loop {
            let f = files(dir);
            let count = |suffix: &str| f.iter().filter(|x| x.ends_with(suffix)).count();
            if count(".dsf") == n && count(".sum") == n && count(".part") == 0 && f.len() == 2 * n {
                return;
            }
            assert!(t.elapsed() < Duration::from_secs(5), "never settled: {f:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn one_read_is_capped_whatever_the_client_asks() {
        let d = private_dir();
        let f = Fake::open();
        let c = cache(d.path(), 1 << 40, 60_000, 1, &f);
        // A file larger than the cap on a read: 24 MiB of audio, asked for with len = u64::MAX.
        let v = view("z", 24 * 32); // 24 * 32 steps of 32 KiB = 24 MiB
        let got = c.read(&v, 92, u64::MAX).unwrap();
        assert_eq!(got.len() as u64, MAX_READ);
        assert_eq!(got, expected(&v)[92..92 + MAX_READ as usize]);
        // And the rest by asking again, as every client does.
        let more = c.read(&v, 92 + MAX_READ, u64::MAX).unwrap();
        assert_eq!(more.len() as u64, v.plan.size - 92 - MAX_READ);
    }

    #[test]
    fn header_and_tag_never_render() {
        let d = private_dir();
        let f = Fake::open();
        let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
        let v = view("a", 4);
        assert_eq!(c.read(&v, 0, 92).unwrap(), v.plan.header);
        assert_eq!(c.read(&v, 0, 10).unwrap(), v.plan.header[..10]);
        assert_eq!(c.read(&v, v.plan.data_end, 1000).unwrap(), v.plan.tag.to_vec());
        assert_eq!(c.read(&v, v.plan.size, 10).unwrap(), Vec::<u8>::new());
        assert_eq!(c.read(&v, v.plan.size + 5, 10).unwrap(), Vec::<u8>::new());
        assert_eq!(f.started.load(Ordering::SeqCst), 0, "a header or tag read rendered");
        assert!(files(d.path()).is_empty());
    }

    #[test]
    fn a_whole_read_is_the_file_and_two_readers_share_one_render() {
        let d = private_dir();
        let f = Fake::open();
        let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
        let v = view("b", 16);
        let (c2, v2) = (c.clone(), v.clone());
        let t = std::thread::spawn(move || read_all(&c2, &v2, 7000).unwrap());
        let mine = read_all(&c, &v, 100_000).unwrap();
        assert_eq!(mine, expected(&v));
        assert_eq!(t.join().unwrap(), expected(&v));
        assert_eq!(f.started.load(Ordering::SeqCst), 1);
        settle(d.path(), 1);
        assert_eq!(files(d.path()), [format!("{}.dsf", v.key), format!("{}.sum", v.key)]);
        // Random ranges, concurrent, against the whole.
        let e = expected(&v);
        for (off, len) in [
            (0, 1),
            (91, 3),
            (92, 4096),
            (100_000, 50_000),
            (v.plan.size - 5, 100),
            (v.plan.data_end - 2, 10),
        ] {
            let end = (off + len).min(v.plan.size);
            assert_eq!(c.read(&v, off, len).unwrap(), e[off as usize..end as usize], "{off}+{len}");
        }
        assert_eq!(f.started.load(Ordering::SeqCst), 1, "a finished file was rendered again");
    }

    #[test]
    fn a_read_is_served_while_the_render_is_still_going_and_waits_past_it() {
        let d = private_dir();
        let f = Fake::gated();
        let c = cache(d.path(), 1 << 30, 300, 1, &f);
        let v = view("c", 16);
        // Two steps (64 KiB: one flush) allowed: the first 64 KiB of audio are readable, not more.
        f.allow(2);
        let got = patient(|| c.read(&v, 92, 1000)).unwrap();
        assert_eq!(got, expected(&v)[92..1092]);
        assert_eq!(f.finished.load(Ordering::SeqCst), 0, "served before the render ended");
        // Past the render point: waits for the wait (300 ms), then Timeout.
        let t = Instant::now();
        assert_eq!(c.read(&v, 3 * STEP, 100), Err(Error::Timeout));
        assert!(t.elapsed() >= Duration::from_millis(250));
        // The render goes on, and a later read gets there.
        f.allow(u64::MAX);
        assert_eq!(patient(|| read_all(&c, &v, 1 << 20)).unwrap(), expected(&v));
        assert_eq!(f.started.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_failed_render_leaves_nothing_and_cools_off_after_three() {
        let d = private_dir();
        let f = Fake::open();
        *f.fail_at.lock().unwrap() = Some(5);
        let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
        let v = view("d", 16);
        for i in 0..FAILS {
            let e = c.read(&v, 92 + 8 * STEP, 100).unwrap_err();
            assert!(matches!(e, Error::Render(ref m) if m.contains("boom")), "try {i}: {e:?}");
            // the thread removes the entry after notifying: let it finish
            let t = Instant::now();
            while !files(d.path()).is_empty() && t.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(files(d.path()).is_empty(), "files left: {:?}", files(d.path()));
            assert_eq!(c.used(), 0);
        }
        let started = f.started.load(Ordering::SeqCst);
        assert!(matches!(c.read(&v, 92 + 8 * STEP, 100), Err(Error::Cooling(_))));
        assert_eq!(f.started.load(Ordering::SeqCst), started, "a cooling file was rendered");
        // Another file is unaffected, and header reads still work for the cooling one.
        assert_eq!(c.read(&v, 0, 92).unwrap(), v.plan.header);
        *f.fail_at.lock().unwrap() = None;
        let w = view("e", 4);
        assert_eq!(read_all(&c, &w, 1 << 20).unwrap(), expected(&w));
    }

    #[test]
    fn a_render_of_the_wrong_size_is_a_failure_not_a_file() {
        let d = private_dir();
        let f = Fake::open();
        f.wrong_size.store(true, Ordering::SeqCst);
        let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
        let v = view("f", 4);
        // Audio already written may be served before the check at the end of the render finds the
        // size wrong (the check is a guard against a bug: the bad file must not be kept).
        let _ = read_all(&c, &v, 1 << 20);
        let t = Instant::now();
        while f.finished.load(Ordering::SeqCst) == 0 || !files(d.path()).is_empty() || c.used() != 0 {
            assert!(t.elapsed() < Duration::from_secs(5), "the bad file was kept: {:?}", files(d.path()));
            std::thread::sleep(Duration::from_millis(5));
        }
        // Nothing of it is served from the cache from now on: the next read renders again.
        let before = f.started.load(Ordering::SeqCst);
        let _ = read_all(&c, &v, 1 << 20);
        assert_eq!(f.started.load(Ordering::SeqCst), before + 1, "a file that failed its check was reused");
    }

    /// Readers get the header and the tag from the plan, so a file that holds others would mix two files.
    #[test]
    fn a_render_with_another_header_or_tag_is_not_kept() {
        let v = view("A", 4);
        // The first and the last byte of each.
        for at in [0, HEADER_LEN - 1, v.plan.data_end, v.plan.size - 1] {
            let d = private_dir();
            let f = Fake::open();
            *f.spoil.lock().unwrap() = Some(at);
            let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
            // Audio already written may be served before the check at the end of the render.
            let _ = c.read(&v, HEADER_LEN, 10);
            let t = Instant::now();
            while c.stats().failed + c.stats().finished == 0 {
                assert!(t.elapsed() < Duration::from_secs(60), "byte {at}: the render never ended");
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!((c.stats().failed, c.stats().finished), (1, 0), "byte {at}");
            assert!(files(d.path()).is_empty(), "byte {at}: kept: {:?}", files(d.path()));
            assert_eq!(c.used(), 0, "byte {at}");
            // Rendered again, right this time, it is served and kept.
            *f.spoil.lock().unwrap() = None;
            assert_eq!(read_all(&c, &v, 1 << 20).unwrap(), expected(&v), "byte {at}");
            settle(d.path(), 1);
        }
    }

    #[test]
    fn closing_cancels_a_render_and_deletes_the_part() {
        let d = private_dir();
        let f = Fake::gated();
        let c = cache(d.path(), 1 << 30, 100, 1, &f);
        let v = view("g", 16);
        f.allow(1);
        assert_eq!(c.read(&v, 100_000, 10), Err(Error::Timeout));
        assert!(files(d.path()).iter().any(|n| n.ends_with(".part")));
        c.close();
        assert!(files(d.path()).is_empty(), "left: {:?}", files(d.path()));
        assert_eq!(c.read(&v, 100_000, 10), Err(Error::Closed));
    }

    /// Two closes at once (a signal's 10 s deadline and the end of the session, as the lab saw): the
    /// second must not return while the first is still stopping the renders, or the process exits with
    /// a `.part` on disk.
    #[test]
    fn a_second_close_waits_for_the_first() {
        let d = private_dir();
        let f = Fake::open();
        // A render that notices the cancel only after a step: closing takes a while.
        *f.step_sleep.lock().unwrap() = Duration::from_millis(400);
        let c = cache(d.path(), 1 << 30, 100, 1, &f);
        let v = view("q", 16);
        assert_eq!(c.read(&v, 100_000, 10), Err(Error::Timeout));
        assert!(files(d.path()).iter().any(|n| n.ends_with(".part")));
        let first = c.clone();
        let t = std::thread::spawn(move || first.close());
        // The first close has taken the render threads and is joining them.
        std::thread::sleep(Duration::from_millis(100));
        c.close();
        assert!(files(d.path()).is_empty(), "the second close returned with: {:?}", files(d.path()));
        t.join().unwrap();
    }

    #[test]
    fn renders_run_one_at_a_time_and_the_rest_queue() {
        let d = private_dir();
        let f = Fake::gated();
        let c = cache(d.path(), 1 << 30, 200, 1, &f);
        let (a, b) = (view("h", 16), view("i", 4));
        f.allow(0);
        // A reader stays on `a`: its render has the slot, and the second file is queued behind it.
        let hold = c.entry(&a).unwrap();
        f.wait_started();
        assert_eq!(c.read(&b, 100_000, 10), Err(Error::Timeout), "the second one is queued behind the first");
        assert_eq!(f.started.load(Ordering::SeqCst), 1);
        drop(hold);
        f.allow(u64::MAX);
        assert_eq!(patient(|| read_all(&c, &a, 1 << 20)).unwrap(), expected(&a));
        assert_eq!(patient(|| read_all(&c, &b, 1 << 20)).unwrap(), expected(&b));
        assert_eq!(f.started.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn the_least_recently_used_file_goes_first_and_an_oversized_one_is_refused() {
        let d = private_dir();
        let f = Fake::open();
        let one = plan(4, 100).size;
        let c = cache(d.path(), 2 * one + 10, 60_000, 1, &f);
        let (a, b, cc) = (view("j", 4), view("k", 4), view("l", 4));
        read_all(&c, &a, 1 << 20).unwrap();
        settle(d.path(), 1);
        read_all(&c, &b, 1 << 20).unwrap();
        settle(d.path(), 2);
        c.read(&a, 92, 10).unwrap(); // a is used again
        read_all(&c, &cc, 1 << 20).unwrap();
        let t = Instant::now();
        while files(d.path()).len() != 4 || files(d.path()).iter().any(|x| x.ends_with(".part")) {
            assert!(t.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            files(d.path()),
            [
                format!("{}.dsf", a.key),
                format!("{}.sum", a.key),
                format!("{}.dsf", cc.key),
                format!("{}.sum", cc.key)
            ],
            "b was the least recently used"
        );
        assert!(c.used() <= 2 * one + 10);
        // Larger than the whole cache: refused at once (a header can claim a very long track), nothing
        // is evicted for it and nothing is created.
        let big = view("m", 16);
        let before = files(d.path());
        assert!(matches!(c.read(&big, 92, 100), Err(Error::Refused(_))));
        assert_eq!(files(d.path()), before);
    }

    #[test]
    fn a_restart_deletes_unfinished_files_and_adopts_finished_ones() {
        let d = private_dir();
        let f = Fake::open();
        let v = view("n", 4);
        {
            let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
            read_all(&c, &v, 1 << 20).unwrap();
            settle(d.path(), 1);
            c.close();
        }
        std::fs::write(d.path().join(format!("{}.part", view("o", 4).key)), b"half").unwrap();
        // A finished file of the wrong size is not trusted.
        std::fs::write(d.path().join(format!("{}.dsf", view("p", 4).key)), b"short").unwrap();
        let g = Fake::open();
        let c = cache(d.path(), 1 << 30, 60_000, 1, &g);
        assert!(!files(d.path()).iter().any(|n| n.ends_with(".part")));
        assert_eq!(read_all(&c, &v, 1 << 20).unwrap(), expected(&v));
        assert_eq!(g.started.load(Ordering::SeqCst), 0, "an adopted file was rendered again");
        let w = view("p", 4);
        assert_eq!(read_all(&c, &w, 1 << 20).unwrap(), expected(&w));
        assert_eq!(g.started.load(Ordering::SeqCst), 1);
    }

    /// A file kept under the key with a good digest, but of another size than the plan's now.
    #[test]
    fn a_kept_file_of_another_size_is_rendered_again_and_counted_once() {
        let d = private_dir();
        let f = Fake::open();
        let (old, new) = (view("B", 4), view("B", 6));
        assert_eq!(old.key, new.key);
        {
            let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
            read_all(&c, &old, 1 << 20).unwrap();
            settle(d.path(), 1);
            c.close();
        }
        let g = Fake::open();
        let c = cache(d.path(), 1 << 30, 60_000, 1, &g);
        assert_eq!(c.used(), old.plan.size, "the old file was not adopted");
        assert_eq!(read_all(&c, &new, 1 << 20).unwrap(), expected(&new));
        settle(d.path(), 1);
        assert_eq!(g.started.load(Ordering::SeqCst), 1);
        assert_eq!(c.used(), new.plan.size, "the old file stays in the books");
    }

    fn plant_victim(dir: &Path) -> std::path::PathBuf {
        let victim = dir.parent().unwrap().join(format!("victim-{}", std::process::id()));
        std::fs::write(&victim, b"precious").unwrap();
        victim
    }

    #[test]
    fn a_planted_link_is_neither_followed_nor_deleted_through() {
        let d = private_dir();
        let root = d.path().join("c");
        let f = Fake::open();
        let c = cache(&root, 1 << 30, 60_000, 1, &f);
        let v = view("q", 4);
        let victim = plant_victim(&root);
        // A symlink where the unfinished file goes, and one where the digest goes.
        std::os::unix::fs::symlink(&victim, root.join(format!("{}.part", v.key))).unwrap();
        let e = c.read(&v, 100_000, 10).unwrap_err();
        assert!(matches!(e, Error::Cache(ref m) if m.contains("not a regular file")), "{e:?}");
        assert_eq!(std::fs::read(&victim).unwrap(), b"precious", "the link was followed");
        assert!(
            root.join(format!("{}.part", v.key)).symlink_metadata().unwrap().file_type().is_symlink(),
            "the link was removed"
        );
        assert_eq!(f.started.load(Ordering::SeqCst), 0);
        // And a link where the finished file would be adopted: not adopted, not followed.
        let w = view("r", 4);
        std::os::unix::fs::symlink(&victim, root.join(format!("{}.dsf", w.key))).unwrap();
        std::os::unix::fs::symlink(&victim, root.join(format!("{}.sum", w.key))).unwrap();
        c.close();
        let again = cache(&root, 1 << 30, 60_000, 1, &f);
        assert_eq!(
            std::fs::read(&victim).unwrap(),
            b"precious",
            "start-up followed or removed through a link"
        );
        assert!(root.join(format!("{}.dsf", w.key)).symlink_metadata().is_ok(), "a foreign link was removed");
        // Rendering it works up to the end and is then refused at the name (audio already written may
        // be served meanwhile): the link is not replaced and the unfinished file is removed.
        let _ = read_all(&again, &w, 1 << 20).is_ok();
        let t = Instant::now();
        while f.finished.load(Ordering::SeqCst) < 1
            || files(&root).iter().any(|n| n.starts_with(&w.key) && n.ends_with(".part"))
        {
            assert!(t.elapsed() < Duration::from_secs(5), "never ended: {:?}", files(&root));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            root.join(format!("{}.dsf", w.key)).symlink_metadata().unwrap().file_type().is_symlink(),
            "the link was replaced"
        );
        assert_eq!(again.used(), 0, "a refused file stays in the books");
        assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
        std::fs::remove_file(&victim).unwrap();
    }

    #[test]
    fn foreign_files_are_left_alone_at_start() {
        let d = private_dir();
        let root = d.path().join("c");
        std::fs::create_dir(&root).unwrap();
        std::os::unix::fs::PermissionsExt::set_mode(
            &mut std::fs::metadata(&root).unwrap().permissions(),
            0o700,
        );
        std::fs::set_permissions(&root, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        std::fs::write(root.join("README.txt"), b"mine").unwrap();
        std::fs::write(root.join("Some Album - 01 - Title.dsf"), b"a disc name is no cache name").unwrap();
        std::fs::create_dir(root.join(format!("{}.dsf", view("s", 4).key))).unwrap();
        let f = Fake::open();
        let c = cache(&root, 1 << 30, 60_000, 1, &f);
        assert_eq!(files(&root).len(), 3, "{:?}", files(&root));
        // A file of the same key as a folder cannot be adopted or replaced by a render either.
        let v = view("s", 4);
        // The read may be served from the render's own file, or fail: either way, once the render has ended
        // (its rename onto the folder fails and its file goes), the folder is still a folder and nothing
        // foreign was touched. (A check of the read's result alone raced with the render's end.)
        let _ = c.read(&v, 100_000, 10);
        let t = Instant::now();
        while files(&root).iter().any(|n| n.ends_with(".part")) {
            assert!(t.elapsed() < Duration::from_secs(30), "never ended: {:?}", files(&root));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(root.join(format!("{}.dsf", v.key)).is_dir(), "the folder was replaced");
        assert!(root.join("README.txt").exists() && root.join("Some Album - 01 - Title.dsf").exists());
    }

    #[test]
    fn a_kept_file_is_checked_against_its_digest_before_it_is_served() {
        let d = private_dir();
        let f = Fake::open();
        let v = view("t", 4);
        {
            let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
            read_all(&c, &v, 1 << 20).unwrap();
            settle(d.path(), 1);
            c.close();
        }
        let dsf = d.path().join(format!("{}.dsf", v.key));
        // One flipped bit inside the audio, the size unchanged.
        let mut bytes = std::fs::read(&dsf).unwrap();
        bytes[5000] ^= 1;
        std::fs::write(&dsf, &bytes).unwrap();
        let g = Fake::open();
        let c = cache(d.path(), 1 << 30, 60_000, 1, &g);
        assert_eq!(read_all(&c, &v, 1 << 20).unwrap(), expected(&v), "a corrupt cached file was served");
        assert_eq!(g.started.load(Ordering::SeqCst), 1, "it was not rendered again");
        settle(d.path(), 1);
        // The stored digest is wrong (or gone): the same.
        c.close();
        std::fs::write(d.path().join(format!("{}.sum", v.key)), b"0000\n").unwrap();
        let h = Fake::open();
        let c = cache(d.path(), 1 << 30, 60_000, 1, &h);
        assert_eq!(read_all(&c, &v, 1 << 20).unwrap(), expected(&v));
        assert_eq!(h.started.load(Ordering::SeqCst), 1);
        settle(d.path(), 1);
        c.close();
        std::fs::remove_file(d.path().join(format!("{}.sum", v.key))).unwrap();
        let i = Fake::open();
        let c = cache(d.path(), 1 << 30, 60_000, 1, &i);
        // No digest: not trusted, removed at start (complete or absent).
        assert!(files(d.path()).is_empty(), "{:?}", files(d.path()));
        assert_eq!(read_all(&c, &v, 1 << 20).unwrap(), expected(&v));
        assert_eq!(i.started.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_limits_refuse_at_once_and_never_hang() {
        let d = private_dir();
        let f = Fake::gated();
        let v = view("u", 8);
        // The free space the cache must leave is more than the file system has.
        let c =
            Cache::open(d.path(), Limits::new(1 << 30, u64::MAX / 2), Duration::from_secs(30), 1, f.clone())
                .unwrap();
        let t = Instant::now();
        assert!(matches!(c.read(&v, 100_000, 10), Err(Error::Refused(_))));
        assert!(t.elapsed() < Duration::from_secs(1), "a refusal waited");
        assert_eq!(f.started.load(Ordering::SeqCst), 0);
        assert!(files(d.path()).is_empty());
        // The cap holds what renders have reserved: a second file does not fit beside the first.
        let one = plan(8, 100).size;
        let c = cache(d.path(), one + one / 2, 200, 1, &f);
        let (a, b) = (view("v", 8), view("w", 8));
        assert_eq!(c.read(&a, 100_000, 10), Err(Error::Timeout), "the first is reserved and renders (gated)");
        // Queued behind the running render: it waits its time (it is judged when it starts, not before).
        assert_eq!(c.read(&b, 100_000, 10), Err(Error::Timeout));
        c.close();
    }

    #[test]
    fn a_file_with_no_room_beside_the_running_renders_is_refused_and_not_cooled_off() {
        let d = private_dir();
        let f = Fake::gated();
        let one = plan(8, 100).size;
        // Two slots, but room for one file only.
        let c = cache(d.path(), one + one / 2, 200, 2, &f);
        let (a, b) = (view("C", 8), view("D", 8));
        assert_eq!(c.read(&a, 100_000, 10), Err(Error::Timeout), "the first renders (gated)");
        // More often than failures are allowed: a refusal is none.
        for _ in 0..=FAILS {
            let e = c.read(&b, 100_000, 10).unwrap_err();
            assert!(matches!(e, Error::Refused(ref m) if m.contains("taken by renders")), "{e:?}");
        }
        assert_eq!((c.stats().started, c.stats().failed, c.used()), (1, 0, one));
        // The first is not disturbed, and once it is finished it makes room for the second.
        f.allow(u64::MAX);
        assert_eq!(patient(|| read_all(&c, &a, 1 << 20)).unwrap(), expected(&a));
        settle(d.path(), 1);
        assert_eq!(patient(|| read_all(&c, &b, 1 << 20)).unwrap(), expected(&b));
        settle(d.path(), 1);
        assert_eq!(c.used(), one);
    }

    #[test]
    fn orphans_are_removed_at_start() {
        let d = private_dir();
        let f = Fake::open();
        let (a, b) = (view("x", 4), view("y", 4));
        std::fs::write(d.path().join(format!("{}.sum", a.key)), b"lonely").unwrap();
        std::fs::write(d.path().join(format!("{}.dsf", b.key)), b"no digest").unwrap();
        let _c = cache(d.path(), 1 << 30, 100, 1, &f);
        assert!(files(d.path()).is_empty(), "{:?}", files(d.path()));
    }

    /// A scan that reads the first 4 KiB of audio of each file: each file's render starts and is given
    /// up at once when the next file's reader needs the slot; none runs on for nobody, none finishes,
    /// nothing is kept, and every read is served. Renders started per file read: 1, each after the
    /// first 64 KiB it is allowed here (in production, until its next progress report).
    #[test]
    fn a_scanner_reading_a_little_of_every_file_gives_each_render_up_when_the_next_reader_comes() {
        let d = private_dir();
        let f = Fake::gated();
        f.allow(2); // two steps (64 KiB) of every render, then it stalls
        let c = Cache::open(
            d.path(),
            // The idle time is out of reach, so no render goes for want of readers: each is given up for
            // the NEXT reader, whatever the speed of the host; the last one stays until the cache is closed.
            Limits::new(1 << 40, 0)
                .with_idle(Duration::from_secs(3600))
                .with_grace(Duration::from_millis(20)),
            Duration::from_secs(120),
            1,
            f.clone(),
        )
        .unwrap();
        for i in 0..200 {
            let v = view(&format!("{i:03}"), 8);
            assert_eq!(c.read(&v, 92, 4096).unwrap(), expected(&v)[92..92 + 4096], "file {i}");
        }
        // The first 199 were given up for the next reader; the last has nobody and runs on, stalled.
        let t = Instant::now();
        while c.stats().preempted < 199 {
            assert!(t.elapsed() < Duration::from_secs(30), "{:?}", c.stats());
            std::thread::sleep(Duration::from_millis(10));
        }
        let s = c.stats();
        assert_eq!(
            (s.started, s.finished, s.failed, s.dropped_unwanted, s.preempted, s.cancelled_idle),
            (200, 0, 0, 0, 199, 0),
            "{s:?}"
        );
        // Closing removes what the last one had written and joins every thread: nothing is kept.
        c.close();
        assert_eq!(c.stats().threads_held, 0, "{:?}", c.stats());
        assert!(files(d.path()).is_empty() && c.used() == 0, "{:?}", files(d.path()));
    }

    /// The rule itself, with no clock: a render nobody reads from, whose last read was longer ago than the
    /// grace, is given up for a reader that waits for the slot. The last read is set directly.
    #[test]
    fn a_render_silent_past_the_grace_is_given_up_for_a_reader_that_waits() {
        let d = private_dir();
        let f = Fake::gated();
        let c = Cache::open(
            d.path(),
            Limits::new(1 << 40, 0).with_idle(Duration::from_secs(3600)).with_grace(Duration::from_secs(5)),
            Duration::from_secs(20),
            1,
            f.clone(),
        )
        .unwrap();
        let (a, b) = (view("a", 8), view("b", 8));
        f.allow(1);
        let hold = c.entry(&a).unwrap();
        let entry = hold.entry.clone();
        f.wait_started();
        drop(hold);
        // A's last reader left ten seconds ago (the grace is five); B waits for the slot.
        *lock(&entry.wanted) =
            Instant::now().checked_sub(Duration::from_secs(10)).expect("a clock past ten seconds");
        // A stays gated (it cannot finish) until B has taken its slot: whatever the speed of the host, the
        // only way out for A is to be given up.
        let cb = c.clone();
        let vb = b.clone();
        let reader = std::thread::spawn(move || cb.read(&vb, 92, 4096));
        let t = Instant::now();
        while c.stats().preempted < 1 {
            assert!(t.elapsed() < Duration::from_secs(60), "{:?}", c.stats());
            std::thread::sleep(Duration::from_millis(5));
        }
        // B's own render may now run to the end.
        f.allow(u64::MAX);
        assert_eq!(reader.join().unwrap().unwrap(), expected(&b)[92..92 + 4096]);
        assert_eq!(c.stats().preempted, 1, "{:?}", c.stats());
    }

    /// The other side of the rule, with no clock: a render whose last read is inside the grace is NOT given
    /// up for a reader that waits, however long the host takes to schedule it.
    #[test]
    fn a_render_read_within_the_grace_is_kept_against_a_reader_that_waits() {
        let d = private_dir();
        let f = Fake::gated();
        let c = Cache::open(
            d.path(),
            Limits::new(1 << 40, 0)
                .with_idle(Duration::from_secs(3600))
                .with_grace(Duration::from_secs(3600)),
            Duration::from_millis(300),
            1,
            f.clone(),
        )
        .unwrap();
        let (a, b) = (view("a", 8), view("b", 8));
        f.allow(1);
        let hold = c.entry(&a).unwrap();
        f.wait_started();
        drop(hold);
        // B waits for the slot, which A (gated: it stays running) holds, and gives up after its wait; A,
        // read from a moment ago, is never given up for it.
        assert!(matches!(c.read(&b, 92, 4096), Err(Error::Timeout)));
        assert_eq!(c.stats().preempted, 0, "{:?}", c.stats());
        assert_eq!(c.stats().cancelled_idle, 0, "{:?}", c.stats());
    }

    /// Readers that give up while queued (their wait ran out) leave nothing to start: the queue is
    /// dropped when the slot frees, and only the file somebody still waits for is rendered.
    #[test]
    fn a_queued_render_nobody_waits_for_is_dropped_not_started() {
        let d = private_dir();
        let f = Fake::gated();
        let c = Cache::open(
            d.path(),
            Limits::new(1 << 40, 0)
                .with_idle(Duration::from_millis(150))
                .with_grace(Duration::from_millis(20)),
            Duration::from_millis(20),
            1,
            f.clone(),
        )
        .unwrap();
        // A reader stays on file A, whose render is gated: the slot is wanted, A is not given up.
        let hold = c.entry(&view("a", 8)).unwrap();
        f.wait_started();
        // Fifty files are read once each and the readers give up (20 ms): queued behind A, unwanted.
        for i in 0..50 {
            assert_eq!(c.read(&view(&format!("q{i:02}"), 8), 100_000, 10), Err(Error::Timeout));
        }
        assert_eq!(f.started.load(Ordering::SeqCst), 1, "only A's render is running");
        // The fifty left the line as their readers left: they are not held in memory until a slot frees.
        assert_eq!(c.stats().dropped_unwanted, 50, "{:?}", c.stats());
        assert_eq!(c.0.state.lock().unwrap().queue.len(), 0);
        assert_eq!(c.0.state.lock().unwrap().entries.len(), 1, "only A is known");
        // A's reader leaves: A goes after the idle time.
        drop(hold);
        let t = Instant::now();
        while c.stats().cancelled_idle < 1 {
            assert!(t.elapsed() < Duration::from_secs(5), "{:?}", c.stats());
            std::thread::sleep(Duration::from_millis(10));
        }
        let s = c.stats();
        assert_eq!((s.started, s.dropped_unwanted, s.cancelled_idle), (1, 50, 1), "{s:?}");
        assert!(files(d.path()).is_empty() && c.used() == 0);
    }

    /// The Security Auditor's case (a): one listener whose render is ahead of them reads in bursts, with
    /// pauses between reads; another client touches 50 other files meanwhile. The listener's render
    /// is started once, finishes, and every read of it succeeds with the right bytes: it was never
    /// "unread" for as long as the grace, so no waiting reader took its slot.
    #[test]
    fn a_listener_whose_render_is_ahead_keeps_it_against_a_scan() {
        let d = private_dir();
        let f = Fake::open();
        *f.step_sleep.lock().unwrap() = Duration::from_millis(4); // 24 steps: about 100 ms of rendering
        let c = Cache::open(
            d.path(),
            // Out of reach of any host's scheduling: what this test shows is that the other readers cannot
            // take the listener's slot or make its render start twice; the grace rule itself is the subject of
            // the two tests above, which set the last read directly.
            Limits::new(1 << 40, 0)
                .with_idle(Duration::from_secs(3600))
                .with_grace(Duration::from_secs(3600)),
            Duration::from_secs(20),
            1,
            f.clone(),
        )
        .unwrap();
        let a = view("a", 24);
        let (ca, aa) = (c.clone(), a.clone());
        let listener = std::thread::spawn(move || {
            // Bursts of 64 KiB every 25 ms (far under the grace: a slow or loaded host does not reach it) until the
            // whole file is read.
            let mut got = Vec::new();
            while (got.len() as u64) < aa.plan.size {
                let d = ca.read(&aa, got.len() as u64, 64 << 10).unwrap();
                got.extend_from_slice(&d);
                std::thread::sleep(Duration::from_millis(25));
            }
            got
        });
        // The scan: 4 KiB of audio of 50 other files, one after another, each waiting for its turn.
        let cs = c.clone();
        let scan = std::thread::spawn(move || {
            let mut ok = 0;
            for i in 0..50 {
                if cs.read(&view(&format!("s{i:02}"), 8), 100_000, 4096).is_ok() {
                    ok += 1;
                }
            }
            ok
        });
        assert_eq!(listener.join().unwrap(), expected(&a), "the listener got the wrong bytes");
        let scanned = scan.join().unwrap();
        let t = Instant::now();
        while c.stats().finished < 1 {
            assert!(t.elapsed() < Duration::from_secs(5), "{:?}", c.stats());
            std::thread::sleep(Duration::from_millis(5));
        }
        let s = c.stats();
        // A was started ONCE and finished; it was never given up for the scan's readers.
        assert_eq!(
            f.by_key.lock().unwrap()[&a.key],
            1,
            "A's render was started again after being given up: {s:?}"
        );
        assert_eq!(s.failed, 0, "{s:?}");
        assert_eq!(s.cancelled_idle, 0, "{s:?}");
        assert!(
            files(d.path()).contains(&format!("{}.dsf", a.key)),
            "A is not in the cache: {:?}",
            files(d.path())
        );
        eprintln!("listener and scan: {s:?}; {scanned} of 50 scanned files were served");
    }

    /// Case (b): two readers on two files, one slot. The first renders and is read steadily; the
    /// second waits for the slot and gets all of its bytes after the first's render is done. Both get
    /// every byte; two renders were started and both finished; none was given up.
    #[test]
    fn two_listeners_on_two_files_with_one_slot_both_get_every_byte() {
        let d = private_dir();
        let f = Fake::open();
        *f.step_sleep.lock().unwrap() = Duration::from_millis(4);
        let c = Cache::open(
            d.path(),
            // The grace is out of reach, so no timing of the host can make a render be given up: the hand-off
            // of the slot is what is shown (the rule itself: the two tests on the grace above).
            Limits::new(1 << 40, 0).with_grace(Duration::from_secs(3600)),
            Duration::from_secs(20),
            1,
            f.clone(),
        )
        .unwrap();
        let (a, b) = (view("a", 24), view("b", 24));
        let listen = |c: Cache, v: View| {
            std::thread::spawn(move || {
                let mut got = Vec::new();
                while (got.len() as u64) < v.plan.size {
                    let d = c.read(&v, got.len() as u64, 64 << 10).unwrap();
                    got.extend_from_slice(&d);
                    std::thread::sleep(Duration::from_millis(25));
                }
                got
            })
        };
        let (ta, tb) = (listen(c.clone(), a.clone()), listen(c.clone(), b.clone()));
        assert_eq!(ta.join().unwrap(), expected(&a));
        assert_eq!(tb.join().unwrap(), expected(&b));
        let t = Instant::now();
        while c.stats().finished < 2 {
            assert!(t.elapsed() < Duration::from_secs(5), "{:?}", c.stats());
            std::thread::sleep(Duration::from_millis(5));
        }
        let s = c.stats();
        assert_eq!(
            (s.started, s.finished, s.failed, s.preempted, s.cancelled_idle),
            (2, 2, 0, 0, 0),
            "{s:?}"
        );
    }

    #[test]
    fn finished_render_threads_are_joined_not_kept_for_the_life_of_the_daemon() {
        let d = private_dir();
        let f = Fake::open();
        let c = cache(d.path(), 1 << 40, 60_000, 1, &f);
        for i in 0..150 {
            let v = view(&format!("{i:03}"), 1);
            read_all(&c, &v, 1 << 20).unwrap();
        }
        let t = Instant::now();
        while c.stats().finished < 150 {
            assert!(t.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        // One more render joins the finished ones before it starts.
        read_all(&c, &view("zzz", 1), 1 << 20).unwrap();
        let s = c.stats();
        assert!(
            s.threads_held <= 3,
            "{} render threads are held after {} renders",
            s.threads_held,
            s.started
        );
        assert!(s.started >= 151);
    }

    #[test]
    fn a_render_thread_that_cannot_start_fails_its_readers_at_once() {
        let d = private_dir();
        let f = Fake::open();
        let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
        let v = view("1", 4);
        c.0.fail_spawn.store(true, Ordering::SeqCst);
        let t = Instant::now();
        let e = c.read(&v, 100_000, 10).unwrap_err();
        assert!(matches!(e, Error::Render(ref m) if m.contains("cannot start a render thread")), "{e:?}");
        assert!(
            t.elapsed() < Duration::from_secs(1),
            "the reader waited for a render that was never going to run"
        );
        assert!(files(d.path()).is_empty(), "left: {:?}", files(d.path()));
        assert_eq!(c.used(), 0);
        // Not stuck: the next read renders.
        assert_eq!(read_all(&c, &v, 1 << 20).unwrap(), expected(&v));
    }

    #[test]
    fn a_kept_file_is_checked_once_however_many_read_it_at_first() {
        let d = private_dir();
        let f = Fake::open();
        let v = view("2", 16);
        {
            let c = cache(d.path(), 1 << 30, 60_000, 1, &f);
            read_all(&c, &v, 1 << 20).unwrap();
            settle(d.path(), 1);
            c.close();
        }
        let g = Fake::open();
        let c = cache(d.path(), 1 << 30, 60_000, 1, &g);
        std::thread::scope(|s| {
            for _ in 0..6 {
                s.spawn(|| assert_eq!(read_all(&c, &v, 100_000).unwrap(), expected(&v)));
            }
        });
        assert_eq!(c.stats().verified, 1, "the digest was computed more than once");
        assert_eq!(g.started.load(Ordering::SeqCst), 0);
    }
}
