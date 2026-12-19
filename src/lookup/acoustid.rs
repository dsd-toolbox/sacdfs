// SPDX-License-Identifier: GPL-3.0-or-later

//! `sacdfs tags fetch --acoustid` (#296): the last resort for a disc that nothing else identifies.
//! Each track of the stereo area is fingerprinted ([`super::fingerprint`]) and looked up in
//! AcoustID, whose answers name MusicBrainz recordings and the releases that hold them. The
//! releases that hold the most of the disc's tracks go to the same checks as every other lookup
//! (track count and durations, then agreement), with one more: the release's tracks must be the
//! fingerprinted recordings, in order ([`super::Step::Fingerprint`]).
//!
//! The bounds, from #185 and #296: one disc at a time on one thread, at nice 19 and the idle I/O
//! class (set by the command); a pause while the load average is over a limit; a daily budget of
//! discs, kept with what became of each disc in the tags directory, so that a restart or the next
//! day's run goes on where it was; at most 3 requests a second to AcoustID; timeouts on every
//! request and on `fpcalc`; bounded retries; a stop (Ctrl-C, SIGTERM) between seconds of audio
//! that writes nothing half done and keeps the state. In a mount (`--musicbrainz=acoustid`, step
//! 2 of #296) the worker also waits, before each track, until no client has read audio for
//! [`QUIET_AFTER_READ`] ([`note_audio_read`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::fingerprint::{self, FPCALC_TIMEOUT, Fed};
use super::mb::{self, Hit, Transport, encode, is_mbid};
use super::{now_secs, path_hash, stamp};
use crate::disc::Disc;

/// The service. Fixed, as MusicBrainz's is: what is sent, and to whom, has one documented answer.
pub const API: &str = "https://api.acoustid.org/v2/lookup";
/// The variable naming a loopback stand-in for [`API`] (the whole lookup address), read only by a
/// build with the `mock-endpoints` feature (`mb::endpoint`).
pub const MOCK_VAR: &str = "SACDFS_MOCK_ACOUSTID";
/// Time between two requests, retries included. AcoustID allows 3 a second; this keeps under it
/// with room for a clock's jitter.
pub const MIN_INTERVAL: Duration = Duration::from_millis(400);
/// Discs fingerprinted a day, unless told otherwise.
pub const DEFAULT_BUDGET: usize = 20;
/// A disc fingerprinted without a match is fingerprinted again after this long: AcoustID grows.
pub const RETRY_REFUSED: Duration = Duration::from_secs(30 * 24 * 3600);
/// Shortest track fingerprinted, in seconds: Chromaprint gives nothing for under about 3 s, and
/// little a lookup can trust for under 10.
pub const MIN_SECONDS: u32 = 10;
/// Least score of an AcoustID result taken.
pub const MIN_SCORE: f64 = 0.5;
/// Most releases read from MusicBrainz for one disc: those holding the most of its tracks.
pub const MAX_RELEASES: usize = 5;
/// What is asked of AcoustID: the recordings of each result, with the ids of their releases.
const META: &str = "recordings+releaseids";
/// Tries of one request.
const ATTEMPTS: u32 = 4;
/// Wait before the second try; it doubles after that.
const BACKOFF: Duration = Duration::from_secs(2);
/// Wait between looks at the load average while it is too high.
const LOAD_POLL: Duration = Duration::from_secs(15);
/// Most recordings kept of one track's answer, and most releases of one recording.
#[doc(hidden)]
pub const MAX_RECORDINGS: usize = 32;
#[doc(hidden)]
pub const MAX_RELEASES_PER_RECORDING: usize = 256;
/// The first line of the state file.
/// How long a disc's fingerprints are kept after a failed MusicBrainz read, so that the retry
/// reads only MusicBrainz and spends neither AcoustID requests nor budget.
pub const KEEP_PRINTS: Duration = Duration::from_secs(24 * 3600);
/// Most tracks and ids of kept fingerprints read back from the state file.
#[doc(hidden)]
pub const MAX_KEPT_TRACKS: usize = 512;

const STATE_HEADER: &str = "sacdfs acoustid 1";
/// The state file, in the tags directory (hidden, so never taken for a tags file).
pub const STATE_FILE: &str = ".acoustid-state";
/// The lock taken while the state file is read, changed and written, so that a mount's worker and
/// a `tags fetch --acoustid` run on the same tags directory share one budget.
pub const STATE_LOCK: &str = ".acoustid-state.lock";
/// Longest wait for [`STATE_LOCK`]; after it the change goes on without the lock (a stale or
/// planted lock file can't stop the run).
const LOCK_WAIT: Duration = Duration::from_secs(5);

/// Why a request gave nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No usable answer, after the retries.
    Failed(String),
    /// The service refused this client or its key: nothing more is asked in this run.
    Stop(String),
}

/// In a mount: how long after a client's last read of audio fingerprinting may go on.
pub const QUIET_AFTER_READ: Duration = Duration::from_secs(10);

/// The process's clock base for [`AUDIO_READ_MS`].
static BASE: OnceLock<Instant> = OnceLock::new();
/// When a client last read audio, in ms after [`BASE`] plus 1; 0: never.
static AUDIO_READ_MS: AtomicU64 = AtomicU64::new(0);

fn since_base_ms() -> u64 {
    BASE.get_or_init(Instant::now).elapsed().as_millis().try_into().unwrap_or(u64::MAX)
}

/// Notes that a client read audio now: the serving side calls this on every read of a track
/// file, so it is one clock read and, at most once in 100 ms, one relaxed store.
pub fn note_audio_read() {
    let now = since_base_ms().saturating_add(1);
    let last = AUDIO_READ_MS.load(Ordering::Relaxed);
    if last == 0 || now.saturating_sub(last) >= 100 {
        AUDIO_READ_MS.store(now, Ordering::Relaxed);
    }
}

/// How long ago a client last read audio; `None`: never in this process.
pub fn since_audio_read() -> Option<Duration> {
    match AUDIO_READ_MS.load(Ordering::Relaxed) {
        0 => None,
        at => Some(Duration::from_millis((since_base_ms() + 1).saturating_sub(at))),
    }
}

/// The key as given, trimmed, if it has the form of an AcoustID key: letters and digits only.
pub fn checked_key(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty() || key.len() > 64 || !key.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("the AcoustID key must be letters and digits only".to_owned());
    }
    Ok(key.to_owned())
}

/// Whether `fpcalc` runs (`fpcalc -version`).
pub fn fpcalc_runs(fpcalc: &Path) -> bool {
    std::process::Command::new(fpcalc)
        .arg("-version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// What the run is given.
#[derive(Clone, Debug)]
pub struct Config {
    /// The AcoustID application key: each user's own. Never logged.
    pub key: String,
    /// The `fpcalc` program.
    pub fpcalc: PathBuf,
    /// Discs fingerprinted a day.
    pub budget: usize,
    /// The 1-minute load average over which fingerprinting waits; `None`: never waits.
    pub max_load: Option<f64>,
    /// Wait between requests.
    pub interval: Duration,
    /// Wait before the second try of a request.
    pub backoff: Duration,
    /// Tracks shorter than this, in seconds, are not fingerprinted.
    pub min_seconds: u32,
    /// In a mount: fingerprinting waits until no client has read audio for this long; `None`
    /// (`tags fetch`): never waits for that.
    pub quiet_after_read: Option<Duration>,
}

impl Config {
    /// A configuration with the service's pace and the default budget.
    pub fn new(key: String, fpcalc: PathBuf) -> Config {
        let cpus = thread::available_parallelism().map_or(1, |n| n.get());
        Config {
            key,
            fpcalc,
            budget: DEFAULT_BUDGET,
            max_load: Some(cpus as f64),
            interval: MIN_INTERVAL,
            backoff: BACKOFF,
            min_seconds: MIN_SECONDS,
            quiet_after_read: None,
        }
    }
}

/// What a run did, for its summary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// Discs that would have been fingerprinted.
    pub queued: usize,
    /// Discs fingerprinted.
    pub done: usize,
    /// Discs not fingerprinted: done before without a match, recently.
    pub skipped: usize,
    /// Discs left for another day: the budget was spent.
    pub deferred: usize,
    /// Tracks fingerprinted.
    pub tracks: usize,
    /// Requests to AcoustID.
    pub requests: usize,
}

/// One disc's fingerprints, as AcoustID answered them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prints {
    /// Per track of the stereo area, in order: the recordings AcoustID gave.
    pub recordings: Vec<BTreeSet<String>>,
    /// The releases holding the most of those tracks, most first.
    pub releases: Vec<Hit>,
}

/// Builds a disc's [`Prints`] from the per-track AcoustID answers (empty for skipped tracks),
/// returning the prints and how many tracks AcoustID knew.
#[doc(hidden)]
pub fn prints_from_tracks(tracks: Vec<Vec<(String, Vec<String>)>>) -> (Prints, usize) {
    let mut recordings = Vec::with_capacity(tracks.len());
    let mut by_release: BTreeMap<String, usize> = BTreeMap::new();
    let mut answered = 0usize;
    for found in tracks {
        let mut recs = BTreeSet::new();
        let mut rels = BTreeSet::new();
        for (rec, releases) in found {
            recs.insert(rec);
            rels.extend(releases);
        }
        answered += usize::from(!recs.is_empty());
        for r in rels {
            *by_release.entry(r).or_default() += 1;
        }
        recordings.push(recs);
    }
    let mut releases: Vec<(String, usize)> = by_release.into_iter().collect();
    releases.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let need = required_hits(answered);
    let releases: Vec<Hit> = releases
        .into_iter()
        .filter(|(_, n)| *n >= need)
        .take(MAX_RELEASES)
        .map(|(id, _)| Hit { id, track_counts: Vec::new() })
        .collect();
    (Prints { recordings, releases }, answered)
}

/// What became of a disc fingerprinted, as kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// Matched: its tags file says so as well.
    Matched,
    /// No confident match.
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    len: u64,
    mtime: u64,
    how: Settled,
    at: u64,
}

/// Fingerprints kept for a disc whose MusicBrainz read failed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Kept {
    len: u64,
    mtime: u64,
    at: u64,
    prints: Prints,
}

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// `Prints` as one text field pair: tracks split by `|`, recordings by `,`.
#[doc(hidden)]
pub fn prints_text(p: &Prints) -> (String, String) {
    let recs: Vec<String> =
        p.recordings.iter().map(|t| t.iter().map(String::as_str).collect::<Vec<_>>().join(",")).collect();
    let rels: Vec<&str> = p.releases.iter().map(|h| h.id.as_str()).collect();
    (recs.join("|"), rels.join(","))
}

/// Parses `Prints` from its two state-file fields (for tests and fuzzing).
#[doc(hidden)]
pub fn prints_from(recs: &str, rels: &str) -> Option<Prints> {
    let mut recordings = Vec::new();
    for t in recs.split('|') {
        let set: BTreeSet<String> = t.split(',').filter(|r| !r.is_empty()).map(str::to_owned).collect();
        if !set.iter().all(|r| id_ok(r)) {
            return None;
        }
        recordings.push(set);
    }
    if recordings.len() > MAX_KEPT_TRACKS {
        return None;
    }
    let releases: Vec<Hit> = rels
        .split(',')
        .filter(|r| !r.is_empty())
        .map(|r| Hit { id: r.to_owned(), track_counts: Vec::new() })
        .collect();
    if releases.len() > MAX_RELEASES || !releases.iter().all(|h| id_ok(&h.id)) {
        return None;
    }
    Some(Prints { recordings, releases })
}

/// The discs fingerprinted, by a hash of their path, and today's count.
#[doc(hidden)]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct State {
    file: Option<PathBuf>,
    day: u64,
    count: usize,
    entries: HashMap<String, Entry>,
    kept: HashMap<String, Kept>,
}

impl State {
    /// Parses a state file from raw bytes, enforcing the same UTF-8 and size bounds as [`State::load`].
    #[doc(hidden)]
    pub fn parse_bytes(bytes: &[u8]) -> State {
        if bytes.len() as u64 > crate::safe_file::MAX_STATE_TEXT {
            return State::default();
        }
        match std::str::from_utf8(bytes) {
            Ok(text) => State::parse(text),
            Err(_) => State::default(),
        }
    }

    /// Parses a state file from its UTF-8 text.
    #[doc(hidden)]
    pub fn parse(text: &str) -> State {
        let mut s = State::default();
        let mut lines = text.lines();
        if lines.next() != Some(STATE_HEADER) {
            return s;
        }
        for line in lines {
            let f: Vec<&str> = line.split('\t').collect();
            match f[..] {
                ["day", day, count] => {
                    if let (Ok(d), Ok(c)) = (day.parse(), count.parse()) {
                        (s.day, s.count) = (d, c);
                    }
                }
                ["prints", hash, len, mtime, at, recs, rels] => {
                    if let (Ok(len), Ok(mtime), Ok(at), Some(prints)) =
                        (len.parse(), mtime.parse(), at.parse(), prints_from(recs, rels))
                    {
                        s.kept.insert(hash.to_owned(), Kept { len, mtime, at, prints });
                    }
                }
                [hash, len, mtime, how, at] => {
                    let how = match how {
                        "matched" => Settled::Matched,
                        "refused" => Settled::Refused,
                        _ => continue,
                    };
                    if let (Ok(len), Ok(mtime), Ok(at)) = (len.parse(), mtime.parse(), at.parse()) {
                        s.entries.insert(hash.to_owned(), Entry { len, mtime, how, at });
                    }
                }
                _ => {}
            }
        }
        s
    }

    /// Renders this state to its file text form.
    #[doc(hidden)]
    pub fn to_text(&self) -> String {
        let mut text = format!("{STATE_HEADER}\nday\t{}\t{}\n", self.day, self.count);
        let mut rows: Vec<_> = self.entries.iter().collect();
        rows.sort_by(|a, b| a.0.cmp(b.0));
        for (h, e) in rows {
            let how = if e.how == Settled::Matched { "matched" } else { "refused" };
            text.push_str(&format!("{h}\t{}\t{}\t{how}\t{}\n", e.len, e.mtime, e.at));
        }
        let mut kept: Vec<_> = self.kept.iter().collect();
        kept.sort_by(|a, b| a.0.cmp(b.0));
        for (h, k) in kept {
            let (recs, rels) = prints_text(&k.prints);
            text.push_str(&format!("prints\t{h}\t{}\t{}\t{}\t{recs}\t{rels}\n", k.len, k.mtime, k.at));
        }
        text
    }

    fn load(file: Option<PathBuf>) -> State {
        // As every read in the tags directory: no link followed, a regular file only, and bounded.
        let Some((text, _)) = file
            .as_deref()
            .and_then(|f| crate::safe_file::read_text(f, crate::safe_file::MAX_STATE_TEXT).ok())
        else {
            return State { file, ..State::default() };
        };
        let mut s = State::parse(&text);
        s.file = file;
        s
    }

    /// Runs `change` on the state as it is on disk now, under [`STATE_LOCK`], saves it if
    /// `change` says it changed something, and keeps the result. Another process (a mount's
    /// worker, a `tags fetch --acoustid` run) may have written the file since it was last read.
    fn update<R>(&mut self, change: impl FnOnce(&mut State) -> (R, bool)) -> (R, Result<(), String>) {
        let Some(file) = self.file.clone() else {
            let (r, _) = change(self);
            return (r, Ok(()));
        };
        let _lock = lock_state(&file);
        let mut fresh = State::load(Some(file));
        let (r, changed) = change(&mut fresh);
        let saved = if changed { fresh.save() } else { Ok(()) };
        *self = fresh;
        (r, saved)
    }

    fn today(&mut self) -> usize {
        let d = now_secs() / 86_400;
        if d != self.day {
            (self.day, self.count) = (d, 0);
        }
        self.count
    }

    fn settled(&self, image: &Path) -> Option<Entry> {
        let st = stamp(image)?;
        self.entries.get(&path_hash(image)).copied().filter(|e| {
            (e.len, e.mtime) == st
                && (e.how == Settled::Matched || now_secs().saturating_sub(e.at) < RETRY_REFUSED.as_secs())
        })
    }

    /// Whether it noted anything (`image` is still there).
    fn note(&mut self, image: &Path, how: Settled) -> bool {
        let Some((len, mtime)) = stamp(image) else { return false };
        self.entries.insert(path_hash(image), Entry { len, mtime, how, at: now_secs() });
        // Settled: the kept fingerprints have done their work.
        self.kept.remove(&path_hash(image));
        true
    }

    /// The fingerprints kept for `image`, if not older than [`KEEP_PRINTS`] and the image is as it was.
    fn kept_for(&self, image: &Path) -> Option<Prints> {
        let st = stamp(image)?;
        let k = self.kept.get(&path_hash(image))?;
        ((k.len, k.mtime) == st && now_secs().saturating_sub(k.at) < KEEP_PRINTS.as_secs())
            .then(|| k.prints.clone())
    }

    /// Whether it kept anything (`image` is still there). Also drops what has expired.
    fn keep(&mut self, image: &Path, prints: &Prints) -> bool {
        let Some((len, mtime)) = stamp(image) else { return false };
        let now = now_secs();
        self.kept.retain(|_, k| now.saturating_sub(k.at) < KEEP_PRINTS.as_secs());
        self.kept.insert(path_hash(image), Kept { len, mtime, at: now, prints: prints.clone() });
        true
    }

    fn save(&self) -> Result<(), String> {
        let Some(file) = self.file.as_deref() else { return Ok(()) };
        let text = self.to_text();
        file.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| crate::tags_cli::write_atomic(file, text.as_bytes()))
            .map_err(|e| format!("{}: {e}", file.display()))
    }
}

/// [`STATE_LOCK`] beside the state file `file`, waited for up to [`LOCK_WAIT`]; `None` (go on
/// without it) when it can't be opened or stays held. Opened as every file in the tags directory:
/// no link followed, and no wait on a FIFO.
fn lock_state(file: &Path) -> Option<crate::platform::FileLock> {
    use crate::platform::{self, OpenFlags};
    let path = file.with_file_name(STATE_LOCK);
    let mut o = fs::OpenOptions::new();
    o.read(true).write(true).create(true).truncate(false);
    platform::set_create_mode(&mut o, crate::safe_file::MODE);
    let opened = platform::set_open_flags(&mut o, OpenFlags::NO_FOLLOW | OpenFlags::NON_BLOCK)
        .open(&path)
        .and_then(|f| platform::refuse_link(&f).map(|()| f))
        .and_then(|f| {
            if f.metadata()?.is_file() {
                Ok(f)
            } else {
                Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a regular file"))
            }
        });
    let mut f = match opened {
        Ok(f) => f,
        Err(e) => {
            log::warn!(
                "acoustid: {}: {e}; the budget is kept without a lock",
                crate::safe_file::shown(&path)
            );
            return None;
        }
    };
    let until = Instant::now() + LOCK_WAIT;
    loop {
        match platform::try_lock(f) {
            Ok(held) => return Some(held),
            Err(back) if Instant::now() < until => {
                f = back;
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                log::warn!(
                    "acoustid: {} stays held; the budget is kept without a lock",
                    crate::safe_file::shown(&path)
                );
                return None;
            }
        }
    }
}

/// Why a disc wasn't fingerprinted, or its fingerprinting failed.
#[derive(Debug)]
pub enum Skip {
    /// Fingerprinted before; said why.
    Settled(String),
    /// The day's budget is spent.
    Budget(usize),
    /// Stopped by a signal: nothing kept of this disc.
    Stopped,
    /// The service said to stay away.
    Stop(String),
    /// No answer from the service.
    Network(String),
    /// This disc: no stereo area, or `fpcalc` failed.
    Local(String),
}

/// A run's AcoustID side: the client, `fpcalc`, the budget and the state.
pub struct Session {
    config: Config,
    transport: Box<dyn Transport + Send>,
    last: Option<Instant>,
    cache: HashMap<String, Vec<(String, Vec<String>)>>,
    state: State,
    stop: Arc<AtomicBool>,
    /// What the run did.
    pub counters: Counters,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the key.
        f.debug_struct("Session").field("counters", &self.counters).finish_non_exhaustive()
    }
}

impl Session {
    /// A session for the tags directory `tags` (where its state is kept), stopped when `stop`
    /// is set.
    pub fn new(
        config: Config,
        transport: Box<dyn Transport + Send>,
        tags: &Path,
        stop: Arc<AtomicBool>,
    ) -> Session {
        Session {
            config,
            transport,
            last: None,
            cache: HashMap::new(),
            state: State::load(Some(tags.join(STATE_FILE))),
            stop,
            counters: Counters::default(),
        }
    }

    /// The flag that stops this session: set, it ends a fingerprint at the next second of audio.
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    /// Whether the run was told to stop.
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Notes what became of `image`, fingerprinted.
    pub fn settle(&mut self, image: &Path, how: Settled) -> Result<(), String> {
        self.state.update(|s| ((), s.note(image, how))).1
    }

    /// The fingerprints kept for `image` after a failed MusicBrainz read: with them the disc is
    /// neither fingerprinted nor counted against the budget again.
    pub fn kept_prints(&mut self, image: &Path) -> Option<Prints> {
        self.state.update(|s| (s.kept_for(image), false)).0
    }

    /// Keeps `prints` of `image` for [`KEEP_PRINTS`].
    pub fn keep_prints(&mut self, image: &Path, prints: &Prints) -> Result<(), String> {
        self.state.update(|s| ((), s.keep(image, prints))).1
    }

    /// Whether `image` may be fingerprinted now: not settled, and within the day's budget.
    /// Counts it against the budget if so.
    pub fn begin(&mut self, image: &Path) -> Result<(), Skip> {
        self.counters.queued += 1;
        let budget = self.config.budget;
        // Looked at and counted in one go under the lock: a run beside this one on the same tags
        // directory sees the count this one took.
        let (verdict, saved) = self.state.update(|s| {
            if let Some(e) = s.settled(image) {
                (Err(Some(e)), false)
            } else if s.today() >= budget {
                (Err(None), false)
            } else {
                s.count += 1;
                (Ok(()), true)
            }
        });
        if let Err(Some(e)) = verdict {
            self.counters.skipped += 1;
            let days = now_secs().saturating_sub(e.at) / 86_400;
            return Err(Skip::Settled(match e.how {
                Settled::Matched => format!("fingerprinted and matched {days} days ago"),
                Settled::Refused => format!(
                    "fingerprinted {days} days ago without a match; asked again after {} days",
                    RETRY_REFUSED.as_secs() / 86_400
                ),
            }));
        }
        if verdict.is_err() {
            self.counters.deferred += 1;
            return Err(Skip::Budget(budget));
        }
        saved.map_err(Skip::Local)?;
        self.counters.done += 1;
        Ok(())
    }

    /// Gives back the budget of a disc [`begin`](Self::begin) counted but that was not fingerprinted
    /// to the end: stopped, no answer, or `fpcalc` failed.
    pub fn abandon(&mut self) {
        self.counters.done = self.counters.done.saturating_sub(1);
        // Today's count only: a disc begun yesterday was counted on yesterday's.
        let day = self.state.day;
        let (_, saved) = self.state.update(|s| {
            let back = s.day == day && s.count > 0;
            if back {
                s.count -= 1;
            }
            ((), back)
        });
        if let Err(e) = saved {
            log::warn!("acoustid: {e}");
        }
    }

    /// Waits while the load average is over the limit, or (in a mount) while a client reads
    /// audio; whether stopped meanwhile.
    fn wait_for_load(&self, say: &mut dyn FnMut(String)) -> bool {
        let (mut said_load, mut said_read) = (false, false);
        loop {
            if self.stopped() {
                return true;
            }
            let reading = self
                .config
                .quiet_after_read
                .and_then(|q| since_audio_read().filter(|&ago| ago < q).map(|ago| q - ago));
            let load = self.config.max_load.and_then(|max| {
                let load = crate::platform::load_average().unwrap_or(0.0);
                (load > max).then_some((load, max))
            });
            let poll = match (reading, load) {
                (None, None) => return false,
                (Some(left), _) => {
                    if !said_read {
                        say("a client reads audio: waiting".to_owned());
                        said_read = true;
                    }
                    left.max(Duration::from_millis(200))
                }
                (None, Some((load, max))) => {
                    if !said_load {
                        say(format!("load average {load:.1} is over {max:.1}: waiting"));
                        said_load = true;
                    }
                    LOAD_POLL
                }
            };
            let until = Instant::now() + poll;
            while Instant::now() < until {
                if self.stopped() {
                    return true;
                }
                thread::sleep(Duration::from_millis(200));
            }
        }
    }

    /// Fingerprints the tracks of area `area` of `disc` (its stereo area) and looks them up.
    pub fn identify(
        &mut self,
        disc: &Disc,
        area: usize,
        say: &mut dyn FnMut(String),
    ) -> Result<Prints, Skip> {
        let tracks: Vec<(u32, u32)> = disc
            .toc()
            .areas
            .get(area)
            .map(|a| a.tracks.iter().map(|t| (t.start_frame, t.duration_frames)).collect())
            .unwrap_or_default();
        let total = tracks.len();
        let mut per_track: Vec<Vec<(String, Vec<String>)>> = Vec::with_capacity(tracks.len());
        let mut audio = 0u64;
        let mut short = 0;
        for (start, duration) in tracks {
            if duration < self.config.min_seconds.saturating_mul(75) {
                short += 1;
                per_track.push(Vec::new());
                continue;
            }
            if self.wait_for_load(say) {
                return Err(Skip::Stopped);
            }
            let stop = self.stop.clone();
            let stopped = move || stop.load(Ordering::Relaxed);
            let r = fingerprint::fpcalc(&self.config.fpcalc, FPCALC_TIMEOUT, |out| {
                fingerprint::stream_track(disc, area, start, duration, out, &stopped)
            });
            let (fp, fed): (String, Fed) = match r {
                Ok(x) => x,
                Err(_) if self.stopped() => return Err(Skip::Stopped),
                Err(e) => return Err(Skip::Local(e)),
            };
            self.counters.tracks += 1;
            audio += u64::from(fed.frames);
            let seconds = (u64::from(duration) + 37) / 75;
            say(format!("track {} of {} fingerprinted", per_track.len() + 1, total));
            let found = self.lookup(&fp, seconds.max(1)).map_err(|e| match e {
                Error::Failed(e) => Skip::Network(format!("AcoustID: {e}")),
                Error::Stop(e) => Skip::Stop(format!("AcoustID: {e}")),
            })?;
            per_track.push(found);
        }
        let (prints, answered) = prints_from_tracks(per_track);
        let skipped = if short > 0 {
            format!(", {short} under {} s left out", self.config.min_seconds)
        } else {
            String::new()
        };
        say(format!(
            "fingerprinted {} tracks ({} s of audio{skipped}): {answered} known to AcoustID, {} releases to read",
            prints.recordings.len() - short,
            audio / 75,
            prints.releases.len()
        ));
        Ok(prints)
    }

    fn pace(&mut self) {
        if let Some(wait) = self.last.and_then(|l| self.config.interval.checked_sub(l.elapsed())) {
            thread::sleep(wait);
        }
        self.counters.requests += 1;
    }

    /// The recordings AcoustID gives for a fingerprint, with their releases' ids.
    fn lookup(&mut self, fp: &str, seconds: u64) -> Result<Vec<(String, Vec<String>)>, Error> {
        let cache_key = format!("{seconds}:{fp}");
        if let Some(v) = self.cache.get(&cache_key) {
            return Ok(v.clone());
        }
        let api = mb::endpoint(API, MOCK_VAR);
        let url = format!(
            "{api}?client={}&meta={META}&duration={seconds}&fingerprint={}&format=json",
            encode(&self.config.key),
            encode(fp)
        );
        let hide = |s: String, key: &str| if key.is_empty() { s } else { s.replace(key, "<key>") };
        let mut problem = String::new();
        for attempt in 0..ATTEMPTS {
            self.pace();
            let answer = self.transport.get(&url);
            self.last = Some(Instant::now());
            let mut wait = self.config.backoff.saturating_mul(1 << attempt);
            match answer {
                Ok(r) if r.status == 200 => {
                    let found = parse_response(r.status, &r.body, &self.config.key)?;
                    self.cache.insert(cache_key, found.clone());
                    return Ok(found);
                }
                Ok(r) if r.status == 429 || r.status >= 500 => {
                    problem = format!("HTTP {}", r.status);
                    wait = mb::wait_after(r.status, r.retry_after, attempt, self.config.backoff).ok_or_else(
                        || Error::Stop(format!("{problem}: the service asks to wait; run this again later")),
                    )?;
                }
                Ok(r) => {
                    return Err(match parse_response(r.status, &r.body, &self.config.key) {
                        Err(e) => e,
                        Ok(_) => Error::Failed(format!("HTTP {}", r.status)),
                    });
                }
                Err(e) => problem = hide(e, &self.config.key),
            }
            if attempt + 1 < ATTEMPTS {
                thread::sleep(wait);
            }
        }
        Err(Error::Failed(format!("{problem}, after {ATTEMPTS} tries")))
    }
}

/// Parses an HTTP response from AcoustID (for [`Session::lookup`] and fuzzing).
#[doc(hidden)]
pub fn parse_response(status: u16, body: &[u8], key: &str) -> Result<Vec<(String, Vec<String>)>, Error> {
    if status == 200 {
        let v: Value = serde_json::from_slice(body)
            .map_err(|e| Error::Failed(format!("the response is not JSON: {e}")))?;
        if v["status"].as_str() != Some("ok") {
            return Err(service_error(&v, status, key));
        }
        Ok(parse_lookup(&v))
    } else {
        let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        Err(service_error(&v, status, key))
    }
}

/// An error answer: a refused key or client stops the run; anything else fails this disc.
fn service_error(v: &Value, status: u16, key: &str) -> Error {
    let code = v["error"]["code"].as_i64();
    // Strip control characters before hiding the key so a control character split inside an echoed
    // key cannot reassemble it afterwards.
    let mut message: String =
        v["error"]["message"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).collect();
    // In case a server or proxy ever echoes the request: the key never shows.
    if !key.is_empty() {
        message = message.replace(key, "<key>");
    }
    let message: String = message.chars().take(200).collect();
    match code {
        // 4: invalid API key; 5: (in old versions) invalid user key; 6: client not allowed.
        Some(4..=6) => Error::Stop(format!(
            "the service refuses the key ({message}): it must be an application key, from acoustid.org's \"New application\""
        )),
        _ => Error::Failed(format!("HTTP {status}, error {}: {message}", code.unwrap_or(-1))),
    }
}

/// The recordings of an answer, each with its releases' ids, from results with a score of at least
/// [`MIN_SCORE`]. Malformed ids are left out.
pub fn parse_lookup(v: &Value) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for r in v["results"].as_array().map_or(&[][..], Vec::as_slice) {
        if r["score"].as_f64().is_none_or(|s| s < MIN_SCORE) {
            continue;
        }
        for rec in r["recordings"].as_array().map_or(&[][..], Vec::as_slice) {
            let Some(id) = rec["id"].as_str().filter(|s| is_mbid(s)) else { continue };
            let releases: Vec<String> = rec["releases"]
                .as_array()
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .filter_map(|r| r["id"].as_str().filter(|s| is_mbid(s)).map(str::to_owned))
                .take(MAX_RELEASES_PER_RECORDING)
                .collect();
            if let Some(k) = out.iter().position(|(i, _)| i == id) {
                let rels = &mut out[k].1;
                for r in releases {
                    if !rels.contains(&r) && rels.len() < MAX_RELEASES_PER_RECORDING {
                        rels.push(r);
                    }
                }
            } else if out.len() < MAX_RECORDINGS {
                out.push((id.to_owned(), releases));
            }
        }
    }
    out
}

/// Tracks of a release that must be the fingerprinted recordings, in order, out of `answered`
/// tracks AcoustID knows: more than half, and at least one.
pub fn required_hits(answered: usize) -> usize {
    (answered / 2 + 1).max(1)
}

/// CPU seconds of this process and the programs it ran (`fpcalc`) that ended.
pub fn cpu_seconds() -> f64 {
    crate::platform::cpu_seconds()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::*;

    #[test]
    fn an_audio_read_is_noted() {
        note_audio_read();
        assert!(since_audio_read().is_some_and(|ago| ago < Duration::from_secs(5)));
    }

    const REC: &str = "00000000-0000-4000-8000-000000000001";
    const REL: &str = "00000000-0000-4000-8000-0000000000aa";

    #[test]
    fn an_answer_gives_recordings_and_releases_of_good_results() {
        let v = json!({"status": "ok", "results": [
            {"id": "x", "score": 0.9, "recordings": [
                {"id": REC, "releases": [{"id": REL}, {"id": "bad"}]},
                {"id": "not-an-id"}
            ]},
            {"id": "y", "score": 0.2, "recordings": [{"id": "00000000-0000-4000-8000-000000000002"}]}
        ]});
        assert_eq!(parse_lookup(&v), vec![(REC.to_owned(), vec![REL.to_owned()])]);
        assert!(parse_lookup(&json!({"status": "ok"})).is_empty());
    }

    #[test]
    fn a_refused_key_stops_the_run() {
        let v = json!({"status": "error", "error": {"code": 4, "message": "invalid API key"}});
        assert!(matches!(service_error(&v, 400, ""), Error::Stop(m) if m.contains("application key")));
        let v = json!({"status": "error", "error": {"code": 3, "message": "invalid fingerprint"}});
        assert!(matches!(service_error(&v, 400, ""), Error::Failed(_)));
    }

    #[test]
    fn more_than_half_must_be_in_order() {
        assert_eq!(required_hits(0), 1);
        assert_eq!(required_hits(1), 1);
        assert_eq!(required_hits(4), 3);
        assert_eq!(required_hits(5), 3);
    }

    #[test]
    fn the_state_keeps_the_days_count_and_the_discs() {
        let d = tempfile::tempdir().unwrap();
        let image = d.path().join("a.iso");
        fs::write(&image, b"x").unwrap();
        let file = d.path().join(STATE_FILE);
        let mut s = State::load(Some(file.clone()));
        assert_eq!(s.today(), 0);
        s.count = 3;
        s.note(&image, Settled::Refused);
        s.save().unwrap();
        let mut s = State::load(Some(file));
        assert_eq!(s.today(), 3);
        assert_eq!(s.settled(&image).map(|e| e.how), Some(Settled::Refused));
        fs::write(&image, b"xy").unwrap();
        assert!(s.settled(&image).is_none(), "a changed image is fingerprinted again");
    }

    /// Two runs on one tags directory (a mount's worker and `tags fetch --acoustid`) share the
    /// day's count and the discs: each change starts from the file as the other left it.
    #[test]
    fn two_runs_share_the_budget_and_the_discs() {
        let d = tempfile::tempdir().unwrap();
        let image = d.path().join("a.iso");
        fs::write(&image, b"x").unwrap();
        let file = d.path().join(STATE_FILE);
        let (mut a, mut b) = (State::load(Some(file.clone())), State::load(Some(file.clone())));
        for _ in 0..2 {
            a.update(|s| {
                s.today();
                s.count += 1;
                ((), true)
            })
            .1
            .unwrap();
        }
        b.update(|s| ((), s.note(&image, Settled::Matched))).1.unwrap();
        let (seen, _) = b.update(|s| (s.today(), false));
        assert_eq!(seen, 2, "b sees a's count");
        let (kept, _) = a.update(|s| (s.settled(&image).map(|e| e.how), false));
        assert_eq!(kept, Some(Settled::Matched), "a sees b's disc");
        assert_eq!(State::load(Some(file)).count, 2);
        assert!(d.path().join(STATE_LOCK).is_file());
    }

    /// A link at the lock's name is not followed: no lock, nothing written through it, and the
    /// change is still made.
    #[cfg(unix)]
    #[test]
    fn a_linked_lock_file_is_not_followed() {
        let d = tempfile::tempdir().unwrap();
        let outside = d.path().join("outside");
        let tags = d.path().join("tags");
        fs::create_dir(&tags).unwrap();
        std::os::unix::fs::symlink(&outside, tags.join(STATE_LOCK)).unwrap();
        let file = tags.join(STATE_FILE);
        assert!(lock_state(&file).is_none());
        let mut s = State::load(Some(file.clone()));
        s.update(|s| {
            s.today();
            s.count += 1;
            ((), true)
        })
        .1
        .unwrap();
        assert!(!outside.exists(), "nothing made through the link");
        assert_eq!(State::load(Some(file)).count, 1);
    }

    #[test]
    fn a_service_message_never_shows_the_key() {
        let v = json!({"status": "error", "error": {"code": 3, "message": "bad request client=Abc123"}});
        assert!(
            matches!(service_error(&v, 400, "Abc123"), Error::Failed(m) if !m.contains("Abc123") && m.contains("<key>"))
        );
    }

    /// A link at the state file's name, to a FIFO or to a file outside the tags directory, isn't
    /// followed: the run starts with an empty state, at once.
    #[cfg(unix)]
    #[test]
    fn a_linked_state_file_is_not_followed() {
        let d = tempfile::tempdir().unwrap();
        let outside = d.path().join("outside");
        fs::write(&outside, format!("{STATE_HEADER}\nday\t{}\t7\n", now_secs() / 86_400)).unwrap();
        assert_eq!(State::load(Some(outside.clone())).count, 7, "read when not a link");
        let fifo = d.path().join("fifo");
        nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::S_IRWXU).unwrap();
        for target in [&outside, &fifo] {
            let tags = tempfile::tempdir().unwrap();
            let file = tags.path().join(STATE_FILE);
            std::os::unix::fs::symlink(target, &file).unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            thread::spawn(move || tx.send(State::load(Some(file)).count).unwrap());
            let count = rx.recv_timeout(Duration::from_secs(10)).expect("the load returns at once");
            assert_eq!(count, 0, "{}", target.display());
        }
    }
}
