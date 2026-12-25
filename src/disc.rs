// SPDX-License-Identifier: GPL-3.0-or-later

//! One disc image: its TOC, the reader of its sectors, and cursors over its audio areas.
//!
//! Seeking is scarletbook's (#28): every area keeps a scarletbook seek index, and a read
//! far into an area starts with a **provisional reading** (`SeekPolicy::Speculative`,
//! specification 4, 4.2 item 8): a search of the frame records' timecodes for a sector
//! whose first frame is numbered below the one wanted, then a reading from there, in reads
//! sized to the range asked for. The positions it gives are exactly a scan's on every
//! image whose frames start in increasing frame number order (any well-formed disc); an
//! area the library has reason to doubt (a TOC that places its audio past the image's end
//! or over the other area, or frame numbers that decrease between the sectors the search
//! read) is read exactly instead (`exact_when_suspect`). The index's seek hints (sectors
//! and the frame number of their first frame record, recorded as cursors read) are kept
//! across mounts by [`crate::index_cache`], so that a seek after a remount near a range
//! read before starts at a hint with one read call.
//!
//! sacdfs adds no SACD knowledge here: it sizes the cursors' ranges, continues them for
//! sequential reads, and reads the image through the cache of open files
//! ([`crate::handles`]).

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use scarletbook::audio::audio_sector_range;
use scarletbook::{
    AreaIndex, FrameContent, Image, IndexOptions, MASTER_TOC_LSN, ReadAt, ReadAtReader, SectorFormat,
    SeekPolicy, Slot, Speculation, SpeculativeOptions, Toc, TrackCursor,
};

use sha2::{Digest, Sha256};

use crate::handles::Stamp;
use crate::index_cache::{AreaShape, ImageKey, IndexCache};

/// Opens the image file at `path` for reading. *Why not `File::open`:* the path (or the link
/// it is) can be replaced between the scan and this open, and an open of a FIFO for reading
/// blocks until a writer comes, holding a worker for good. So it opens with `O_NONBLOCK`,
/// refuses anything but a regular file (`fstat`), and then clears `O_NONBLOCK` again (it means
/// nothing to a regular file on a local filesystem, but goes to the server of a FUSE source):
/// [`crate::platform::open_regular`].
pub fn open_image(path: &Path) -> io::Result<File> {
    crate::platform::open_regular(path)
}

/// Whether `e`, an image's open failing, is a passing condition of the process or the system
/// (out of file descriptors or memory, an I/O error) rather than the image's own content: the
/// image is not left out of its folder for good, its folder is listed again later.
///
/// With the recovery of a damaged master TOC (scarletbook 1.5.0, #975) the library goes on after a read that
/// failed, and a network share that was away for a moment ends in a refusal of the image with
/// the I/O error as its source, no longer in `Error::Io`. *Why the source counts:* the image would be left
/// out for good otherwise.
pub fn transient(e: &scarletbook::Error) -> bool {
    io_cause(e).is_some_and(transient_io)
}

/// The I/O error that `e` is, or that is its source (the first one down the chain), if any. *Why the chain:*
/// scarletbook 1.5.0 refuses an image after a failed read with the I/O error as the source of its own error,
/// no longer as `Error::Io`; everything that asks what failed ([`transient`], the count of `EIO` opens in
/// [`crate::tree`]) has to ask the same way.
pub fn io_cause(e: &scarletbook::Error) -> Option<&io::Error> {
    if let scarletbook::Error::Io(e) = e {
        return Some(e);
    }
    let mut cause = std::error::Error::source(e);
    while let Some(c) = cause {
        if let Some(io) = c.downcast_ref::<io::Error>() {
            return Some(io);
        }
        cause = c.source();
    }
    None
}

/// [`transient`] for an I/O error.
pub fn transient_io(e: &io::Error) -> bool {
    crate::platform::is_transient(e)
}

/// Bytes of DSF audio a seek is assumed to need first (a common read size of players and
/// of the kernel for a random read): a located cursor's range covers its frames, so that
/// the library sizes the first read to them.
const FIRST_READ_BYTES: u64 = 128 << 10;

/// Bytes of frames under assembly a seek index stores at its checkpoints (scarletbook's
/// default is 1 MiB): past it, a start from a checkpoint replays from the frame's first
/// sector instead, still exact. *Why less:* every listed disc keeps an index per area, and
/// memory should stay bounded by `--cache-mb` plus a little.
pub const INLINE_BUDGET: usize = 64 << 10;

/// Thresholds of seeking. The defaults suit real discs; tests make every read that does not
/// continue a cursor start a new reading, to exercise seeking on small images.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    /// A cursor this many frames or fewer behind a read's first missing frame is moved
    /// forward rather than replaced by a new one.
    pub reuse_slack: u32,
    /// A range whose exact start (the area's first sector, or a checkpoint of the seek
    /// index) lies at most this many sectors before its estimated position is read exactly;
    /// any other starts with a provisional reading (`SpeculativeOptions::min_gap_sectors`).
    pub min_gap_sectors: u64,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { reuse_slack: 375, min_gap_sectors: 64 }
    }
}

impl Tuning {
    /// Seek as much as possible: every read that does not continue a cursor exactly starts
    /// a new one, provisionally wherever the library allows it.
    pub fn exhaustive() -> Self {
        Tuning { reuse_slack: 0, min_gap_sectors: 0 }
    }
}

/// DSD bytes of one channel of one frame.
const FRAME_BYTES_PER_CHANNEL: u64 = scarletbook::audio::FRAME_BYTES_PER_CHANNEL as u64;

/// An error reading audio.
#[derive(Debug)]
pub enum ReadError {
    /// The image could not be read.
    Io(io::Error),
    /// The engine refused a read (the image changed size, or an internal check failed).
    Engine(scarletbook::Error),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Io(e) => write!(f, "{e}"),
            ReadError::Engine(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<scarletbook::Error> for ReadError {
    fn from(e: scarletbook::Error) -> Self {
        match e {
            scarletbook::Error::Io(e) => ReadError::Io(e),
            e => ReadError::Engine(e),
        }
    }
}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> Self {
        ReadError::Io(e)
    }
}

/// Calls to images for audio sectors, and their bytes, by every disc of the process.
static TOTAL_READS: AtomicU64 = AtomicU64::new(0);
static TOTAL_BYTES: AtomicU64 = AtomicU64::new(0);

/// Calls to images for audio sectors by every disc of the process so far, and the bytes
/// they read (for diagnostics: sacdfs logs them when it stops).
pub fn total_reads() -> (u64, u64) {
    (TOTAL_READS.load(Ordering::Relaxed), TOTAL_BYTES.load(Ordering::Relaxed))
}

/// The library's disc, read through [`Source`].
pub(crate) type LibDisc = scarletbook::Disc<ReadAtReader<Source>>;

/// The library's image, read through [`Source`]: a cursor reads through a clone of its own.
type LibImage = Image<ReadAtReader<Source>>;

/// What scarletbook reads an image through: each call takes the image's handle from the
/// cache of open files ([`crate::handles`]), opening the file again if the cache closed it,
/// and reads with `pread`. *Why not a file held by the library's disc:* the cache bounds the
/// open files and closes idle ones (#26); a disc kept for every listed image would hold them
/// all open. The library's disc and its clones then keep one image identity for the
/// whole mount, which its cursors and seek index are bound to.
#[derive(Clone, Debug)]
pub struct Source {
    inner: Arc<SourceInner>,
}

#[derive(Debug)]
struct SourceInner {
    /// The image's handle key in [`crate::handles::global`].
    key: u64,
    path: PathBuf,
    /// The image file's length when its TOC was read.
    len: u64,
    /// Whether reads are counted: from the first audio read on, not the TOC's.
    counting: AtomicBool,
    reads: AtomicU64,
    bytes: AtomicU64,
    /// What the TOC was read from, to tell whether another file at the path holds the same
    /// disc ([`Source::open`]).
    layout: Mutex<Layout>,
    /// Set once the file at the path was found to hold another disc, or another length: the
    /// image is then opened as a new one at its folder's next listing ([`Disc::current`]), and
    /// no read of this disc is served any more, from the cache or the file ([`Disc::fresh`]).
    replaced: AtomicBool,
    /// Whether the file's times can't be relied on to show a rewrite (a network or FUSE
    /// filesystem, or no change time): its TOC is then read again every [`FINGERPRINT_EVERY`].
    unreliable: bool,
    /// When the file was last looked at by [`Disc::fresh`], in ms of [`now_ms`] (0: never).
    checked: AtomicU64,
    /// When its TOC was last read again for the fingerprint, in ms of [`now_ms`].
    printed: AtomicU64,
    /// Set while [`Disc::fresh`] looks at the file, so that a stalled source holds one thread.
    looking: AtomicBool,
    /// Set once the disc's cached frames were dropped ([`Disc::mark_purged`]).
    purged: AtomicBool,
    /// Set once the tree was told that the disc was replaced ([`Disc::mark_noted`]).
    noted: AtomicBool,
    /// The first read of the TOC that failed, whatever its kind ([`Source::io_error`]).
    io_error: Mutex<Option<io::Error>>,
}

/// How often the TOC of an image on a filesystem whose times can't be relied on is read again
/// to tell whether the file still holds the same disc (a few small reads).
pub const FINGERPRINT_EVERY: Duration = Duration::from_secs(30);

/// Milliseconds on a clock of the process, never 0: the gates of [`Disc::fresh`] compare these.
/// No system call (a read of the vDSO clock).
fn now_ms() -> u64 {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    EPOCH.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

/// The file an image's TOC was read from, and which bytes of it the TOC was read from.
#[derive(Debug)]
struct Layout {
    /// The file the TOC was read from, or the last one found to hold the same TOC bytes.
    stamp: Stamp,
    /// The ranges the TOC was read from, in the order they were read: `(offset, length)`.
    ranges: Vec<(u64, usize)>,
    /// Their SHA-256, while they are being read.
    hashing: Option<Sha256>,
    /// Their SHA-256, once the TOC was read.
    digest: Option<[u8; 32]>,
}

impl Source {
    fn new(key: u64, path: &Path, len: u64, stamp: Stamp, unreliable: bool) -> Source {
        Source {
            inner: Arc::new(SourceInner {
                key,
                path: path.to_owned(),
                len,
                counting: AtomicBool::new(false),
                reads: AtomicU64::new(0),
                bytes: AtomicU64::new(0),
                layout: Mutex::new(Layout {
                    stamp,
                    ranges: Vec::new(),
                    hashing: Some(Sha256::new()),
                    digest: None,
                }),
                replaced: AtomicBool::new(false),
                unreliable,
                checked: AtomicU64::new(0),
                printed: AtomicU64::new(now_ms()),
                looking: AtomicBool::new(false),
                purged: AtomicBool::new(false),
                noted: AtomicBool::new(false),
                io_error: Mutex::new(None),
            }),
        }
    }

    /// Notes `e`, a failed read of the TOC, whatever its kind: the first one is kept, but one that says the
    /// process or system is short of something wins over the device's `EIO`. *Why:* only `EIO` can ever show
    /// a disc without the area it hides ([`open_checked`]). A short read at the end of a file is no error and
    /// does not come here. Whether the image is tried again later is another question ([`transient`]).
    fn note_io_error(&self, e: &io::Error) {
        if !self.inner.counting.load(Ordering::Relaxed) {
            let mut kept = self.inner.io_error.lock().unwrap_or_else(|p| p.into_inner());
            if kept.as_ref().is_none_or(|k| device_error(k) && transient_io(e) && !device_error(e)) {
                *kept = Some(copy_of(e));
            }
        }
    }

    /// A copy of the first read of the TOC that failed, if any did: what tells a table that could not be
    /// read from a file that is too short for it.
    fn io_error(&self) -> Option<io::Error> {
        self.inner.io_error.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(copy_of)
    }

    fn layout(&self) -> std::sync::MutexGuard<'_, Layout> {
        self.inner.layout.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Notes that the TOC was read: the bytes it was read from are what a re-opened file must
    /// hold ([`Source::open`]), and reads from here on are audio reads, counted.
    fn toc_read(&self) {
        let mut l = self.layout();
        l.digest = l.hashing.take().map(|h| h.finalize().into());
        l.ranges.shrink_to_fit();
        drop(l);
        self.inner.counting.store(true, Ordering::Relaxed);
    }

    /// Opens the image again; refused if its length changed since its TOC was read, or if the
    /// path now leads to a file that holds another TOC.
    ///
    /// *Why:* the TOC and the track layout read at the first open are kept, and are only valid
    /// for a file with the same TOC. A file at the path that is not the one last read (another
    /// file identity or modification time: an image replaced by a copy through a rename, as
    /// rsync and sync tools do, or rewritten in place) has the bytes the TOC was read from read
    /// again from the descriptor just opened, the one the reads are then served from. If they
    /// are the same bytes, it is the same disc and reading carries on from the new file; if
    /// not, or they cannot be read, the open is refused, nothing is read from that file, and
    /// the image is opened as a new one at its folder's next listing ([`Disc::current`]).
    fn open(&self) -> io::Result<(File, Stamp)> {
        let file = open_image(&self.inner.path)?;
        let meta = file.metadata()?;
        if meta.len() != self.inner.len {
            self.inner.replaced.store(true, Ordering::Relaxed);
            return Err(io::Error::other("image file changed size since it was mounted"));
        }
        let stamp = Stamp::of(&file, &meta);
        let (ranges, digest) = {
            let l = self.layout();
            if l.stamp == stamp {
                return Ok((file, stamp));
            }
            match l.digest {
                Some(d) => (l.ranges.clone(), d),
                // Changed while its TOC was being read: that open fails, and is tried again.
                None => return Err(io::Error::other("image file changed while its TOC was read")),
            }
        };
        if toc_digest(&file, &ranges).ok() != Some(digest) {
            self.inner.replaced.store(true, Ordering::Relaxed);
            return Err(io::Error::other("image file holds another disc than when it was listed"));
        }
        self.layout().stamp = stamp;
        Ok((file, stamp))
    }
}

/// Opens the library's disc on `reader`. **The one place that asks the library for the recovery of a
/// damaged master TOC (#975):** the library reads a backup copy, at sector 520 or 530, when the
/// copy at 510 cannot be used, and says so in a warning ([`note_master_toc_copy`]). Only this body
/// changes with the library's version; a disc whose first copy is good opens as it always did.
fn open_library_disc<R: ReadAt>(
    reader: ReadAtReader<R>,
) -> Result<scarletbook::Disc<ReadAtReader<R>>, scarletbook::Error> {
    scarletbook::Disc::open(reader)
}

/// A copy of `e`: its OS error code if it has one, else its kind and text.
fn copy_of(e: &io::Error) -> io::Error {
    match e.raw_os_error() {
        Some(code) => io::Error::from_raw_os_error(code),
        None => io::Error::new(e.kind(), e.to_string()),
    }
}

/// Whether `e` is the device's I/O error (`EIO`).
pub(crate) fn device_error(e: &io::Error) -> bool {
    e.raw_os_error() == Some(crate::platform::IO_ERROR)
}

/// What an open does with a disc that a read error took an area from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OnLost {
    /// The open fails, with one line in the log.
    Refuse,
    /// The same with no line: a later look at a disc that is shown incomplete already.
    RefuseQuietly,
    /// The disc opens without that area, marked ([`Disc::lost`]), if it has another one and the error is
    /// the device's (`EIO`): one that lasted (#1104).
    Show,
}

/// An image that did not open.
#[derive(Debug)]
pub(crate) struct Refused {
    /// Why.
    pub(crate) error: scarletbook::Error,
    /// Only the table of one area could not be read, for an `EIO`, and the other area could: the disc can
    /// be shown without it if that lasts ([`OnLost::Show`]).
    pub(crate) lost_area: bool,
}

impl From<scarletbook::Error> for Refused {
    fn from(error: scarletbook::Error) -> Self {
        Refused { error, lost_area: false }
    }
}

impl From<io::Error> for Refused {
    fn from(e: io::Error) -> Self {
        scarletbook::Error::from(e).into()
    }
}

/// The areas an incomplete disc is shown without, and the error of the read that failed.
#[derive(Debug, Clone)]
pub struct Lost {
    /// Their slots.
    pub slots: Vec<Slot>,
    error: String,
}

/// What [`open_checked`] gives.
struct Checked<R: ReadAt> {
    lib: scarletbook::Disc<ReadAtReader<R>>,
    /// The slots of the areas it lacks ([`areas_missing`]), for the log.
    missing: Vec<Slot>,
    /// Those lost to a read error, on a disc opened without them ([`OnLost::Show`]).
    lost: Option<Lost>,
}

/// [`open_library_disc`], and the check for an area lost to a read error: the disc names an area
/// (a used pointer), the library's disc has none, it says that the table could not be read
/// ([`areas_lost`]), and a read of the TOC failed, of whatever kind (`io_error`, the first one). Such a disc is not the whole
/// disc: the open ends in that I/O error, as with a library that does not recover; whether the image is
/// tried again later is the decision of [`transient`] and of the tree, as for any open that failed. *Why the read error too:* without one, an area that is not
/// there is damage, or a file that is too short, and the disc is shown as it was (#975).
///
/// Such a disc opens all the same, marked, when `on_lost` says so ([`OnLost::Show`]).
fn open_checked<R: ReadAt>(
    image: &Path,
    reader: ReadAtReader<R>,
    io_error: impl Fn() -> Option<io::Error>,
    on_lost: OnLost,
) -> Result<Checked<R>, Refused> {
    let lib = open_library_disc(reader)?;
    let missing = areas_missing(&lib);
    let lost = areas_lost(&lib, &missing);
    if !lost.is_empty() {
        if let Some(e) = io_error() {
            let lost_area = device_error(&e) && !lib.toc().areas.is_empty();
            if lost_area && on_lost == OnLost::Show {
                return Ok(Checked { lib, missing, lost: Some(Lost { slots: lost, error: e.to_string() }) });
            }
            if on_lost != OnLost::RefuseQuietly {
                let names: Vec<&str> = lost.iter().map(|&s| area_name(s)).collect();
                crate::errlog::failed(
                    &format!("image {}", image.display()),
                    format_args!(
                        "{}: the table of the {} area could not be read: {e} (the disc is not shown)",
                        image.display(),
                        names.join(" and the ")
                    ),
                );
            }
            return Err(Refused { error: scarletbook::Error::Io(e), lost_area });
        }
    }
    Ok(Checked { lib, missing, lost: None })
}

/// The name of an area in the log.
fn area_name(slot: Slot) -> &'static str {
    if slot == Slot::TwoChannel { "stereo" } else { "multichannel" }
}

/// The images that were already named in a warning about a master TOC copy (once per image, not
/// at every open: a disc leaves the cache of open images and is opened again).
static COPY_NOTED: Mutex<Vec<(PathBuf, &'static str)>> = Mutex::new(Vec::new());

/// Most images remembered in [`COPY_NOTED`]; past it the list starts again (a warning twice).
const COPY_NOTED_MAX: usize = 1024;

/// Whether `image` is named for the first time in [`COPY_NOTED`] for `what` (a master TOC copy, or an
/// area: one warning per image and cause).
fn first_sighting(image: &Path, what: &'static str) -> bool {
    let mut noted = COPY_NOTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if noted.iter().any(|(p, w)| p == image && *w == what) {
        return false;
    }
    if noted.len() >= COPY_NOTED_MAX {
        noted.clear();
    }
    noted.push((image.to_owned(), what));
    true
}

/// The [`first_sighting`] of the area `slot` of a disc shown incomplete.
fn incomplete_sighting(slot: Slot) -> &'static str {
    if slot == Slot::TwoChannel { "area-unreadable stereo" } else { "area-unreadable multichannel" }
}

/// Forgets that `image`, now gone, was named as shown incomplete.
pub(crate) fn forget_incomplete(image: &Path) {
    for slot in [Slot::TwoChannel, Slot::Multichannel] {
        forget_sighting(image, incomplete_sighting(slot));
    }
}

/// Forgets that `image` was named for `what`: should it happen again, that is news.
fn forget_sighting(image: &Path, what: &'static str) {
    let mut noted = COPY_NOTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    noted.retain(|(p, w)| !(p == image && *w == what));
}

/// A library warning of the code `master-toc-copy-used` (with the sector it read) becomes one
/// warning in the log per image, naming the copy used: the disc's first master TOC copy is damaged,
/// and it is served from a backup. Returns whether `code` was that warning (then it is not
/// logged again as a debug line).
pub(crate) fn note_master_toc_copy(image: &Path, code: &str, lsn: Option<u32>) -> bool {
    if code != "master-toc-copy-used" {
        return false;
    }
    if first_sighting(image, "master-toc-copy-used") {
        let copy = lsn.map_or_else(|| "a backup copy".to_owned(), |l| format!("the copy at sector {l}"));
        log::warn!(
            "{}: the master table of contents at sector {MASTER_TOC_LSN} cannot be used (damaged or not readable); the disc is served from {copy}",
            image.display()
        );
    }
    true
}

/// A library warning of the code `area-toc2-used` (the area's first table is damaged and its second
/// copy was used) becomes one warning in the log per image and area. Returns whether `code` was that
/// warning (then it is not logged again as a debug line).
pub(crate) fn note_area_toc2(image: &Path, code: &str, slot: Option<Slot>) -> bool {
    if code != "area-toc2-used" {
        return false;
    }
    let (what, name) = match slot {
        Some(Slot::TwoChannel) => ("area-toc2-used stereo", "stereo"),
        Some(Slot::Multichannel) => ("area-toc2-used multichannel", "multichannel"),
        _ => ("area-toc2-used", "an"),
    };
    if first_sighting(image, what) {
        log::warn!(
            "{}: the table of contents of the {name} area cannot be used (damaged or not readable); the area is served from its second copy",
            image.display()
        );
    }
    true
}

/// Whether a warning code says that a table of an area could not be read: `area-toc-unreadable` (both
/// copies), or `area-toc1-unreadable` or `area-toc2-unreadable` (scarletbook 1.5.0 gives these two, with
/// `area-signature-invalid`, when one table has no signature and the other cannot be read).
fn unreadable_table(code: &str) -> bool {
    matches!(code, "area-toc-unreadable" | "area-toc1-unreadable" | "area-toc2-unreadable")
}

/// The slots of areas that the master TOC names (a used pointer) and that the library's disc does not have:
/// skipped, because their table is damaged or cannot be read, or the file is too short for it. Such a disc
/// is shown without them, with a warning in the log. An intact disc has none: one with no multichannel area
/// has no used pointer for it.
fn areas_missing<R: ReadAt>(lib: &scarletbook::Disc<ReadAtReader<R>>) -> Vec<Slot> {
    [Slot::TwoChannel, Slot::Multichannel]
        .into_iter()
        .filter(|&slot| lib.toc().master.pointer(slot).is_used() && lib.toc().area(slot).is_none())
        .collect()
}

/// The slots of [`areas_missing`] for which the library says that a table could not be read
/// ([`unreadable_table`]). *Why the warning too:* the area is lost to a read, not to damage. A table
/// whose both copies were read and neither has a signature (`area-signature-invalid` alone) is a damaged
/// disc, and is shown as it was in 0.12.1; so is a file that is too short for the table, with no read error.
fn areas_lost<R: ReadAt>(lib: &scarletbook::Disc<ReadAtReader<R>>, missing: &[Slot]) -> Vec<Slot> {
    missing
        .iter()
        .copied()
        .filter(|&slot| {
            lib.warnings().iter().any(|w| w.slot == Some(slot) && unreadable_table(&w.code.to_string()))
        })
        .collect()
}

/// Sectors one copy of the master TOC takes.
pub(crate) const MASTER_TOC_SECTORS: u32 = 10;

/// Copies of the master TOC a disc holds, one after the other from `MASTER_TOC_LSN` on.
const MASTER_TOC_COPIES: u32 = 3;

/// The sector format of the image `file` of `len` bytes, and the first sector of its first
/// master TOC copy that has the signature; none if no copy has it in any format.
///
/// *Why the copies too (#975):* a disc whose first copy is damaged was not listed at all. The
/// first copy is tried in every format before the others, so an undamaged image costs the
/// reads it always did. A copy that cannot be read is passed over; the error is returned only
/// when no other copy has the signature.
pub(crate) fn find_master_toc(file: &File, len: u64) -> io::Result<Option<(SectorFormat, u32)>> {
    let mut sig = [0u8; 8];
    let mut unreadable = None;
    for copy in 0..MASTER_TOC_COPIES {
        let lsn = MASTER_TOC_LSN + copy * MASTER_TOC_SECTORS;
        for format in SectorFormat::DETECTION_ORDER {
            let at = u64::from(lsn) * format.stored_size() + format.data_offset();
            if at + 8 > len {
                continue;
            }
            match crate::platform::read_exact_at(file, &mut sig, at) {
                Ok(()) if &sig == b"SACDMTOC" => return Ok(Some((format, lsn))),
                Ok(()) => {}
                Err(e) => {
                    unreadable.get_or_insert(e);
                    break;
                }
            }
        }
    }
    unreadable.map_or(Ok(None), Err)
}

/// The SHA-256 of the bytes of `file` in `ranges`, read in that order; an error if any of
/// them is past the file's end.
fn toc_digest(file: &File, ranges: &[(u64, usize)]) -> io::Result<[u8; 32]> {
    let mut h = Sha256::new();
    let mut buf = Vec::new();
    for &(offset, len) in ranges {
        buf.resize(len, 0);
        crate::platform::read_exact_at(file, &mut buf, offset)?;
        h.update(&buf);
    }
    Ok(h.finalize().into())
}

impl ReadAt for Source {
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let s = &self.inner;
        if s.counting.load(Ordering::Relaxed) {
            s.reads.fetch_add(1, Ordering::Relaxed);
            s.bytes.fetch_add(buf.len() as u64, Ordering::Relaxed);
            TOTAL_READS.fetch_add(1, Ordering::Relaxed);
            TOTAL_BYTES.fetch_add(buf.len() as u64, Ordering::Relaxed);
        }
        let file = crate::handles::global()
            .get(s.key, &s.path, || self.open())
            .inspect_err(|e| self.note_io_error(e))?;
        let n = ReadAt::read_at(&*file, offset, buf).inspect_err(|e| self.note_io_error(e))?;
        if !s.counting.load(Ordering::Relaxed) {
            // A read of the TOC: noted, for a later open to check its file against.
            let mut l = self.layout();
            if let Some(h) = l.hashing.as_mut() {
                h.update(&buf[..n]);
                l.ranges.push((offset, n));
            }
        }
        Ok(n)
    }

    fn size(&self) -> io::Result<u64> {
        Ok(self.inner.len)
    }
}

/// Clears [`SourceInner::looking`] when dropped, so also when the look at the file panics: the worker goes
/// on after that, and the file would never be looked at again.
struct Looking<'a>(&'a AtomicBool);

impl Drop for Looking<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// A disc image with its parsed TOC, and scarletbook's disc of it, which keeps the seek
/// index of each area and makes the cursors.
#[derive(Debug)]
pub struct Disc {
    /// Process-unique id of an image a [`crate::tree::Tree`] opened (0 for one opened alone,
    /// to read its TOC), part of the frame cache key.
    pub id: u32,
    /// The image file.
    pub path: PathBuf,
    /// Modification time of the image file, shown on every node under it.
    pub mtime: SystemTime,
    /// Per area of `toc.areas`, in the same order.
    pub areas: Vec<AreaState>,
    /// Seeking thresholds.
    pub tuning: Tuning,
    lib: Arc<LibDisc>,
    /// Set when a cursor hands what it recorded to the seek index, so that a flush of the
    /// persistent seek index looks only at discs that may have changed.
    changed: Arc<AtomicBool>,
    /// Set when the disc is dropped, so that the persistent seek index saves its last
    /// changes at its next flush and then lets go of it (#153).
    retired: Arc<AtomicBool>,
    source: Source,
    /// Cursors that started reading provisionally, and those that read exactly.
    readings: [AtomicU64; 2],
    /// Verdicts on provisional readings that `settle_speculation` has taken: confirmed,
    /// refuted, unverified. Nothing in the mount fills them (#799).
    verdicts: [AtomicU64; 3],
    /// Seek hints loaded from the persistent seek index, per area.
    loaded: Vec<usize>,
    /// 0, or a number of this disc's layout if another disc was listed at its path before in this
    /// mount (#1037): part of the generation the kernel is told, never of a network handle's.
    pub(crate) salt: u32,
    /// Used since the tree last looked, when it bounds what listed images hold (#237).
    pub(crate) referenced: AtomicBool,
    /// The areas a lasting read error hides, if the disc is shown without them (#1104).
    lost: Option<Lost>,
    /// Set once every area could be read again: the disc's folder is then listed again with the
    /// whole disc. Files open on this one read on: what it holds is still right.
    outgrown: AtomicBool,
    /// The whole disc, until the tree takes it ([`Disc::take_whole`]).
    whole: Mutex<Option<Box<Disc>>>,
}

/// Sectors of the verifying pass per round of `Disc::settle_speculation`.
const VERIFY_ROUND_SECTORS: u64 = 1 << 16;

/// One audio area.
#[derive(Debug)]
pub struct AreaState {
    /// Which slot the area came from.
    pub slot: Slot,
    /// Channel count from the area TOC.
    pub channels: u8,
    /// The area's audio sectors that exist in the image, `[start, end)`.
    pub start_lsn: u64,
    /// See `start_lsn`.
    pub end_lsn: u64,
    /// The end of the positions a cursor can read: the area's play time, or less when its
    /// sectors cannot hold that many frames (specification 4, 4.8 item 3).
    readable: u32,
    /// Frames of a located cursor's first range ([`FIRST_READ_BYTES`]).
    first_frames: u32,
}

impl Disc {
    /// Opens an image and reads its TOC, with the persistent seek index installed for the
    /// process ([`crate::index_cache::install`]), if any. The file stays open for audio
    /// reads, as long as the cache of open images ([`crate::handles`]) keeps it.
    pub fn open(path: &Path, id: u32, tuning: Tuning) -> Result<Disc, scarletbook::Error> {
        Self::open_with(path, id, tuning, crate::index_cache::global().map(Arc::as_ref))
    }

    /// [`Disc::open`] with the persistent seek index `cache`: the image's saved seek
    /// indexes are loaded from it (checked by the library), and the disc's are saved to it
    /// by [`IndexCache::flush`].
    pub fn open_with(
        path: &Path,
        id: u32,
        tuning: Tuning,
        cache: Option<&IndexCache>,
    ) -> Result<Disc, scarletbook::Error> {
        Self::open_as(path, id, tuning, cache, OnLost::Refuse).map_err(|r| r.error)
    }

    /// [`Disc::open_with`], with what to do about an area lost to a read error. An incomplete disc
    /// neither takes from the persistent seek index nor is saved to it: its entry stays the
    /// whole disc's (#1104).
    pub(crate) fn open_as(
        path: &Path,
        id: u32,
        tuning: Tuning,
        cache: Option<&IndexCache>,
        on_lost: OnLost,
    ) -> Result<Disc, Refused> {
        let file = open_image(path)?;
        let meta = file.metadata()?;
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        // The TOC is read through the handle that is kept for the audio reads, so that
        // the first audio read does not open the image again (a round trip or two on a
        // network share, #26).
        let handle = crate::handles::next_key();
        let stamp = Stamp::of(&file, &meta);
        let unreliable = crate::platform::unreliable_times(&file);
        crate::handles::global().insert(handle, file, stamp);
        let source = Source::new(handle, path, meta.len(), stamp, unreliable);
        let opened = open_checked(path, ReadAtReader::new(source.clone()), || source.io_error(), on_lost);
        let Checked { mut lib, missing, lost } = match opened {
            Ok(d) => d,
            Err(e) => {
                crate::handles::global().remove(handle);
                return Err(e);
            }
        };
        source.toc_read();
        let cache = cache.filter(|_| lost.is_none());
        for w in lib.warnings() {
            let code = w.code.to_string();
            if !note_master_toc_copy(path, &code, w.lsn) && !note_area_toc2(path, &code, w.slot) {
                log::debug!("{}: {w}", path.display());
            }
        }
        for slot in missing {
            if let Some(l) = lost.as_ref().filter(|l| l.slots.contains(&slot)) {
                if first_sighting(path, incomplete_sighting(slot)) {
                    log::warn!(
                        "{}: the table of contents of the {} area still cannot be read: {}: the disc is shown incomplete, without that area, until it can be read",
                        path.display(),
                        area_name(slot),
                        l.error
                    );
                }
                continue;
            }
            let (what, name) = match slot {
                Slot::TwoChannel => ("area-lost stereo", "stereo"),
                _ => ("area-lost multichannel", "multichannel"),
            };
            if first_sighting(path, what) {
                log::warn!(
                    "{}: the table of contents of the {name} area cannot be read (damaged, or the file is too short); the disc is shown without that area",
                    path.display()
                );
            }
        }
        // The TOC stays in the library's disc, the one copy ([`Disc::toc`], #136).
        let sectors = lib.toc().sectors;
        let areas: Vec<AreaState> = lib
            .toc()
            .areas
            .iter()
            .map(|a| {
                let (start_lsn, end_lsn) = audio_sector_range(a, sectors);
                // What the area's audio sectors in the image can hold (#595): the library's rule.
                let capacity = lib.area_capacity(a.slot).map_or(0, |c| c.capacity);
                let per_frame = FRAME_BYTES_PER_CHANNEL * u64::from(a.channel_count.max(1));
                AreaState {
                    slot: a.slot,
                    channels: a.channel_count,
                    start_lsn,
                    end_lsn,
                    readable: a.playtime_frames().min(u32::try_from(capacity).unwrap_or(u32::MAX)),
                    first_frames: (FIRST_READ_BYTES.div_ceil(per_frame) + 2) as u32,
                }
            })
            .collect();
        let shapes: Vec<AreaShape> = areas
            .iter()
            .map(|a| AreaShape { start_lsn: a.start_lsn, end_lsn: a.end_lsn, channels: a.channels })
            .collect();
        let key = cache.and_then(|_| {
            ImageKey::new(path, &meta)
                .inspect_err(|e| log::debug!("{}: no seek index cache: {e}", path.display()))
                .ok()
        });
        let loaded = match (cache, &key) {
            (Some(c), Some(k)) => c.load(k, &shapes),
            _ => None,
        };
        let policy = SeekPolicy::Speculative(
            SpeculativeOptions::new()
                .with_min_gap_sectors(tuning.min_gap_sectors)
                .with_exact_when_suspect(true),
        );
        let mut saved = Vec::with_capacity(areas.len());
        let mut loaded_hints = vec![0; areas.len()];
        for (i, st) in areas.iter().enumerate() {
            let Some(area) = lib.toc().area(st.slot) else {
                saved.push(None);
                continue;
            };
            let bytes = loaded.as_ref().and_then(|l| l.get(i).cloned().flatten());
            // Built first, so that the borrow of the TOC ends before the library is changed.
            let built = bytes.as_ref().map(|b| AreaIndex::from_bytes(area, sectors, b, INLINE_BUDGET));
            let set = built.is_some_and(|r| {
                r.and_then(|idx| {
                    let n = idx.hint_count();
                    lib.set_seek_index(st.slot, idx).map(|()| loaded_hints[i] = n)
                })
                .inspect_err(|e| log::debug!("{}: saved seek index not used: {e}", path.display()))
                .is_ok()
            });
            if !set {
                if let Err(e) =
                    lib.enable_seek_index(st.slot, IndexOptions::new().with_inline_budget(INLINE_BUDGET))
                {
                    log::debug!("{}: no seek index for the {:?} area: {e}", path.display(), st.slot);
                }
            }
            if let Err(e) = lib.set_seek_policy(st.slot, policy) {
                log::debug!("{}: {e}", path.display());
            }
            saved.push(if set { bytes } else { None });
        }
        let hints: usize = loaded_hints.iter().sum();
        if hints > 0 {
            log::debug!("{}: {hints} seek hints loaded", path.display());
        }
        log_unspecified_layouts(path, lib.toc());
        let lib = Arc::new(lib);
        let changed = Arc::new(AtomicBool::new(false));
        let retired = Arc::new(AtomicBool::new(false));
        if let (Some(cache), Some(key)) = (cache, key) {
            let slots = areas.iter().map(|a| a.slot).collect();
            cache.register(key, shapes, lib.clone(), changed.clone(), retired.clone(), slots, saved);
        }
        Ok(Disc {
            id,
            path: path.to_owned(),
            mtime,
            areas,
            tuning,
            lib,
            changed,
            retired,
            source,
            readings: [AtomicU64::new(0), AtomicU64::new(0)],
            verdicts: [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)],
            loaded: loaded_hints,
            salt: 0,
            referenced: AtomicBool::new(true),
            lost,
            outgrown: AtomicBool::new(false),
            whole: Mutex::new(None),
        })
    }

    /// Whether the disc is shown without an area that a lasting read error hides (#1104).
    pub fn is_incomplete(&self) -> bool {
        self.lost.is_some()
    }

    /// The areas a lasting read error hides, on an incomplete disc.
    pub fn lost(&self) -> Option<&Lost> {
        self.lost.as_ref()
    }

    /// Opens the image of an incomplete disc again. If every area can be read now, the whole disc is
    /// kept for the tree, and `true` is returned. Reads the image, so never called for a request.
    pub(crate) fn look_again(&self) -> bool {
        if self.is_outgrown() {
            return true;
        }
        if !self.current() {
            return false;
        }
        let cache = crate::index_cache::global().map(Arc::as_ref);
        let Ok(whole) = Disc::open_as(&self.path, 0, self.tuning, cache, OnLost::RefuseQuietly) else {
            return false;
        };
        // Another disc put in place since: found by the looks at the file, and taken as another one.
        let (ranges, digest) = {
            let l = self.source.layout();
            (l.ranges.clone(), l.digest)
        };
        let s = &whole.source;
        let file = crate::handles::global().get(s.inner.key, &s.inner.path, || s.open());
        let same = file.is_ok_and(|f| digest.is_some() && toc_digest(&f, &ranges).ok() == digest);
        if !same {
            return false;
        }
        for &slot in self.lost.iter().flat_map(|l| &l.slots) {
            forget_sighting(&self.path, incomplete_sighting(slot));
        }
        *self.whole.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(whole));
        self.outgrown.store(true, Ordering::Release);
        true
    }

    /// Whether every area of this incomplete disc can be read now: its folder is to be listed again.
    pub fn is_outgrown(&self) -> bool {
        self.outgrown.load(Ordering::Acquire)
    }

    /// The whole disc in the place of this incomplete one, once, unless its file changed since. It
    /// keeps this one's salt. *Why:* it is the same disc, and the kernel fails the readers of a file
    /// whose number comes back with another generation (#641).
    pub(crate) fn take_whole(&self) -> Option<Disc> {
        let mut whole = *self.whole.lock().unwrap_or_else(|p| p.into_inner()).take()?;
        whole.salt = self.salt;
        whole.current().then_some(whole)
    }

    /// The table of contents, held once, by the library's disc.
    pub fn toc(&self) -> &Toc {
        self.lib.toc()
    }

    /// A cursor whose next timeline position can be `frame`, for a read of about a
    /// player's first read from there.
    pub fn locate(&self, area: usize, frame: u32) -> Result<Cursor, ReadError> {
        let n = self.area(area)?.first_frames;
        self.locate_for(area, frame, frame.saturating_add(n))
    }

    /// A cursor whose next timeline position can be `frame`, for positions up to `end`
    /// (which sizes its reads; [`Cursor::reserve`] grows it).
    pub fn locate_for(&self, area: usize, frame: u32, end: u32) -> Result<Cursor, ReadError> {
        let st = self.area(area)?;
        let mut c = Cursor {
            area,
            disc_id: self.id,
            channels: st.channels,
            slot: st.slot,
            readable: st.readable,
            window: st.first_frames,
            lib: self.lib.clone(),
            changed: self.changed.clone(),
            image: self.lib.clone_image(),
            cursor: None,
            next_t: frame,
            end: frame,
            started: false,
        };
        c.reserve(self, end.max(frame.saturating_add(1)))?;
        Ok(c)
    }

    fn area(&self, area: usize) -> Result<&AreaState, ReadError> {
        self.areas.get(area).ok_or(ReadError::Io(io::Error::other("no such area")))
    }

    /// Whether the image file at the disc's path still holds this disc: `false` once a re-open
    /// found another disc or another length there ([`Source::open`]). A file that changed since
    /// it was last read (another identity, size, modification time or change time) is checked
    /// here, and if it holds the same disc, kept open for the reads. On a filesystem whose times
    /// can't be relied on ([`FINGERPRINT_EVERY`]) the TOC is also read again now and then, and
    /// compared. Called when the image's folder is listed again, so that an image replaced by
    /// another disc, or rewritten in place with one, is then opened as a new image.
    pub(crate) fn current(&self) -> bool {
        let s = &self.source.inner;
        if s.replaced.load(Ordering::Relaxed) {
            return false;
        }
        s.checked.store(now_ms(), Ordering::Relaxed);
        let known = self.source.layout().stamp;
        match Stamp::at(&s.path) {
            Ok(now) if now != known => {
                if let Ok((file, stamp)) = self.source.open() {
                    crate::handles::global().insert(s.key, file, stamp);
                }
            }
            Ok(_) if s.unreliable => self.fingerprint(false),
            _ => {}
        }
        !s.replaced.load(Ordering::Relaxed)
    }

    /// Reads the bytes the TOC was read from again, at most once per [`FINGERPRINT_EVERY`], and
    /// notes the disc replaced if they differ. The file is read through the cached handle, so
    /// that a file put in place meanwhile is found by its handle's own check.
    fn fingerprint(&self, force: bool) {
        let s = &self.source.inner;
        let (now, last) = (now_ms(), s.printed.load(Ordering::Relaxed));
        if !force
            && (now.saturating_sub(last) < FINGERPRINT_EVERY.as_millis() as u64
                || s.printed.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err())
        {
            return;
        }
        let (ranges, digest) = {
            let l = self.source.layout();
            match l.digest {
                Some(d) => (l.ranges.clone(), d),
                None => return,
            }
        };
        let Ok(file) = crate::handles::global().get(s.key, &s.path, || self.source.open()) else {
            return;
        };
        // Unreadable now (a passing error of the share) is not another disc.
        if toc_digest(&file, &ranges).is_ok_and(|d| d != digest) {
            log::info!("{}: the image file's TOC changed: the disc was replaced", s.path.display());
            s.replaced.store(true, Ordering::Relaxed);
        }
    }

    /// Whether this disc still stands for the file at its path, for a read to go on: at most
    /// once per [`crate::handles::Handles::revalidate_every`] it looks at the file (`Disc::current`); in
    /// between, one atomic load and the process clock, no system call. `false` once the file
    /// holds another disc: nothing of this disc is served from then on, cached or not, so that
    /// a file open on it never reads old and new bytes mixed.
    pub fn fresh(&self) -> bool {
        let s = &self.source.inner;
        if s.replaced.load(Ordering::Relaxed) {
            return false;
        }
        let every = crate::handles::global().revalidate_every().as_millis() as u64;
        let (now, last) = (now_ms(), s.checked.load(Ordering::Relaxed));
        if now.saturating_sub(last) >= every
            && s.checked.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_ok()
        {
            // A look that hangs on a stalled source keeps its own thread only.
            if s.looking.swap(true, Ordering::Acquire) {
                return true;
            }
            let _looking = Looking(&s.looking);
            return self.current();
        }
        true
    }

    /// What the image file was like when it was last found to hold this disc.
    pub(crate) fn stamp(&self) -> Stamp {
        self.source.layout().stamp
    }

    /// The first bytes of the SHA-256 of what the TOC was read from, as a number: tells one
    /// disc at a path from another.
    pub(crate) fn layout_id(&self) -> u64 {
        let digest = self.source.layout().digest.unwrap_or_default();
        digest.iter().take(8).fold(0, |n, &b| (n << 8) | u64::from(b))
    }

    /// Reads the bytes the TOC was read from again now, whatever the interval, as the
    /// fingerprint of an image on an unreliable filesystem does (for tests).
    #[doc(hidden)]
    pub fn fingerprint_now(&self) {
        self.fingerprint(true);
    }

    /// Whether the file at the disc's path was found to hold another disc (`Disc::current`).
    pub fn is_replaced(&self) -> bool {
        self.source.inner.replaced.load(Ordering::Relaxed)
    }

    /// Notes that the disc's cached frames are being dropped; `true` for the first call only.
    pub fn mark_purged(&self) -> bool {
        !self.source.inner.purged.swap(true, Ordering::Relaxed)
    }

    /// Notes that the tree learned of the disc's replacement; `true` for the first call only.
    pub(crate) fn mark_noted(&self) -> bool {
        !self.source.inner.noted.swap(true, Ordering::Relaxed)
    }

    /// Calls to the image for audio sectors so far.
    pub fn sector_reads(&self) -> u64 {
        self.source.inner.reads.load(Ordering::Relaxed)
    }

    /// Bytes of audio sectors read from the image so far.
    pub fn sector_bytes(&self) -> u64 {
        self.source.inner.bytes.load(Ordering::Relaxed)
    }

    /// The seek hints the area's index holds.
    pub fn seek_hints(&self, area: usize) -> usize {
        self.areas.get(area).and_then(|st| self.lib.seek_index(st.slot)).map_or(0, |i| i.hint_count())
    }

    /// The seek hints of the area loaded from the persistent seek index.
    pub fn loaded_hints(&self, area: usize) -> usize {
        self.loaded.get(area).copied().unwrap_or(0)
    }

    /// Cursors that started reading provisionally so far, and those that read exactly.
    pub fn readings(&self) -> (u64, u64) {
        (self.readings[0].load(Ordering::Relaxed), self.readings[1].load(Ordering::Relaxed))
    }

    /// Verdicts taken so far by [`Disc::settle_speculation`]: provisional readings confirmed,
    /// refuted, and left unverified.
    pub fn verdicts(&self) -> (u64, u64, u64) {
        let v = &self.verdicts;
        (v[0].load(Ordering::Relaxed), v[1].load(Ordering::Relaxed), v[2].load(Ordering::Relaxed))
    }

    /// Measurement only (#799), never called by the mount: runs the library's verifying pass
    /// over every area, from a clone of the library disc, and counts the verdicts on the
    /// provisional readings that finished cursors have registered. The pass reads the whole
    /// audio of each area. Returns the verdicts of this call as (confirmed, refuted,
    /// unverified), which [`Disc::verdicts`] adds up.
    ///
    /// # Errors
    ///
    /// Any read error of the pass other than an unreadable sector.
    pub fn settle_speculation(&self) -> Result<(u64, u64, u64), ReadError> {
        let mut pass = (*self.lib).clone();
        let mut got = [0u64; 3];
        for st in &self.areas {
            // A round settles the readings the index held when it began; one more after the
            // pass ends takes those that joined during it.
            while !pass.verify_speculation(st.slot, VERIFY_ROUND_SECTORS)? {}
            for e in self.lib.take_seek_events(st.slot) {
                match e.speculation {
                    Speculation::Confirmed { .. } => got[0] += 1,
                    Speculation::Refuted { .. } => got[1] += 1,
                    _ => got[2] += 1,
                }
            }
        }
        for (v, n) in self.verdicts.iter().zip(got) {
            v.fetch_add(n, Ordering::Relaxed);
        }
        Ok((got[0], got[1], got[2]))
    }

    /// The image file, from the cache of open files (opened again if it was closed), for
    /// a look at where its data is ([`crate::area_data`]). Its file position is shared:
    /// only positioned reads and `lseek` for holes and data are used on it.
    pub(crate) fn file(&self) -> io::Result<crate::handles::SharedFile> {
        let s = &self.source;
        crate::handles::global().get(s.inner.key, &s.inner.path, || s.open())
    }
}

impl Drop for Disc {
    fn drop(&mut self) {
        crate::handles::global().remove(self.source.inner.key);
        self.retired.store(true, Ordering::Release);
    }
}

/// A clone of the library disc's image (no I/O): a reader with a position of its own and
/// the disc's image identity.
trait CloneImage {
    fn clone_image(&self) -> LibImage;
}

impl CloneImage for LibDisc {
    fn clone_image(&self) -> LibImage {
        let mut d = self.clone();
        d.image_mut().clone()
    }
}

/// A forward reader of one area's timeline: a scarletbook range cursor, continued as reads
/// go on.
#[derive(Debug)]
pub struct Cursor {
    /// Which area of the disc.
    pub area: usize,
    disc_id: u32,
    channels: u8,
    slot: Slot,
    /// Positions from here on are missing: see [`AreaState::readable`].
    readable: u32,
    /// The least a range grows by when a read passes its end.
    window: u32,
    lib: Arc<LibDisc>,
    changed: Arc<AtomicBool>,
    image: LibImage,
    /// The library's cursor of `[next_t, end)`; `None` past `readable`, or after a range
    /// the library refused (its positions are missing).
    cursor: Option<TrackCursor>,
    /// The next timeline position this cursor can return.
    next_t: u32,
    end: u32,
    /// Whether the cursor has read, and its reading been counted.
    started: bool,
}

impl Cursor {
    /// The next timeline position this cursor can return.
    pub fn next_position(&self) -> u32 {
        self.next_t
    }

    /// Whether this cursor reads `area` of `disc`.
    pub fn reads(&self, disc: &Disc, area: usize) -> bool {
        self.disc_id == disc.id && self.area == area
    }

    /// Grows the cursor's range to `end`, so that the library sizes its next reads to the
    /// positions a read needs.
    pub fn reserve(&mut self, disc: &Disc, end: u32) -> Result<(), ReadError> {
        let end = end.min(self.readable);
        if end <= self.end || self.next_t >= self.readable {
            return Ok(());
        }
        let next = match self.cursor.take() {
            Some(mut prev) => {
                self.lib.absorb_seek_checkpoints(&mut prev);
                self.changed.store(true, Ordering::Relaxed);
                self.lib.continue_range_frames(prev, self.slot, self.next_t, end)
            }
            None => self.lib.frames_cursor(
                self.slot,
                scarletbook::FrameSpan::Range(self.next_t, end),
                scarletbook::CursorOptions::new(),
            ),
        };
        match next {
            Ok(c) => self.cursor = Some(c),
            Err(e) => log::debug!("{}: frames {}..{end}: {e}", disc.path.display(), self.next_t),
        }
        self.end = end;
        Ok(())
    }

    /// The content of timeline position `t`, which must be at or after
    /// [`Cursor::next_position`]. Positions before `t` are skipped.
    pub fn content(&mut self, disc: &Disc, t: u32) -> Result<FrameContent, ReadError> {
        if t < self.next_t {
            return Err(ReadError::Io(io::Error::other("cursor moved backwards")));
        }
        while self.next_t < t {
            self.pull(disc)?;
        }
        self.pull(disc)
    }

    /// The content of position `next_t`.
    fn pull(&mut self, disc: &Disc) -> Result<FrameContent, ReadError> {
        let t = self.next_t;
        if t >= self.readable {
            self.next_t = t.saturating_add(1);
            return Ok(FrameContent::Missing);
        }
        if t >= self.end {
            self.reserve(disc, t.saturating_add(self.window))?;
        }
        let Some(cur) = self.cursor.as_mut() else {
            self.next_t = t + 1;
            return Ok(FrameContent::Missing);
        };
        let got = cur.next_frame(&mut self.image);
        if !self.started {
            self.started = true;
            let exact = !matches!(cur.speculation(), Speculation::Pending { .. });
            disc.readings[usize::from(exact)].fetch_add(1, Ordering::Relaxed);
        }
        self.next_t = t + 1;
        match got {
            Some(Ok(f)) if f.number == t => Ok(f.content),
            Some(Ok(f)) => Err(ReadError::Io(io::Error::other(format!(
                "the library returned position {} for {t}",
                f.number
            )))),
            Some(Err(e)) => {
                self.cursor = None;
                self.end = t;
                Err(e.into())
            }
            None => Ok(FrameContent::Missing),
        }
    }

    /// The channel count of the area.
    pub fn channels(&self) -> u8 {
        self.channels
    }
}

impl Drop for Cursor {
    /// Hands the seek hints and checkpoints this cursor recorded to the disc's index.
    fn drop(&mut self) {
        if let Some(c) = self.cursor.as_mut() {
            self.lib.absorb_seek_checkpoints(c);
            self.changed.store(true, Ordering::Relaxed);
        }
    }
}

/// Logs, once per disc, the areas without a loudspeaker layout the specification defines
/// (specification 3, 3.4.1): their WAV channel mask and DSF channel type come from the
/// channel count alone ([`crate::wav::channel_mask`], [`dsd2pcm::channels::count_dsf_type`]).
fn log_unspecified_layouts(path: &Path, toc: &Toc) {
    let unspecified: Vec<String> = toc
        .areas
        .iter()
        .filter_map(|a| match a.loudspeaker_layout() {
            scarletbook::LoudspeakerLayout::Unspecified { channels, config, .. } => {
                Some(format!("{:?} area (channel count {channels}, configuration {config:#04x})", a.slot))
            }
            _ => None,
        })
        .collect();
    if !unspecified.is_empty() {
        log::info!(
            "{}: no defined loudspeaker layout in {}; speakers assigned from the channel count",
            path.display(),
            unspecified.join(", ")
        );
    }
}

#[cfg(test)]
mod copy_note_tests {
    use super::*;

    #[test]
    fn a_master_toc_copy_is_named_once_per_image() {
        let (a, b) = (Path::new("/note-test/a.iso"), Path::new("/note-test/b.iso"));
        assert!(first_sighting(a, "x"));
        assert!(!first_sighting(a, "x"));
        assert!(first_sighting(a, "y"));
        assert!(first_sighting(b, "x"));
        assert!(!first_sighting(b, "x"));
    }

    #[test]
    fn only_the_copy_warning_is_taken_over() {
        let image = Path::new("/note-test/c.iso");
        assert!(!note_master_toc_copy(image, "master-toc-copies-differ", None));
        assert!(note_master_toc_copy(image, "master-toc-copy-used", Some(520)));
        assert!(note_master_toc_copy(image, "master-toc-copy-used", Some(520)));
    }
}

#[cfg(test)]
mod transient_tests {
    use super::*;

    /// An image whose reads fail from byte `from` on.
    struct Fails {
        data: Vec<u8>,
        from: u64,
        code: i32,
    }

    impl ReadAt for Fails {
        fn read_at(&self, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
            if pos + buf.len() as u64 > self.from {
                return Err(io::Error::from_raw_os_error(self.code));
            }
            let at = usize::try_from(pos).unwrap().min(self.data.len());
            let n = buf.len().min(self.data.len() - at);
            buf[..n].copy_from_slice(&self.data[at..at + n]);
            Ok(n)
        }

        fn size(&self) -> io::Result<u64> {
            Ok(self.data.len() as u64)
        }
    }

    fn opened(from: u64, code: i32) -> Result<(), scarletbook::Error> {
        let good = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/full-text.iso");
        let data = std::fs::read(good).unwrap();
        open_library_disc(ReadAtReader::new(Fails { data, from, code })).map(drop)
    }

    /// #975: whatever error the library makes of a source that is away for a moment, the image is tried again.
    #[test]
    fn a_source_that_is_away_for_a_moment_is_a_passing_error() {
        let e = opened(0, crate::platform::IO_ERROR).unwrap_err();
        assert!(transient(&e), "every read fails: {e:?}");
        assert!(opened(u64::MAX, 0).is_ok(), "the same image, readable");
    }

    #[test]
    fn an_image_that_is_no_disc_is_not_a_passing_error() {
        let e = open_library_disc(ReadAtReader::new(Fails {
            data: vec![0; 600 * 2048],
            from: u64::MAX,
            code: 0,
        }))
        .map(drop)
        .unwrap_err();
        assert!(!transient(&e), "{e:?}");
    }
}

/// #975, the other half: a read error while the library reads the tables of the areas (scarletbook 1.5.0
/// recovers from one: the area is skipped, and the disc opens without it). Every corpus image, with
/// read errors injected in turn on the master copies and on each area's two tables.
#[cfg(all(test, unix))]
mod lost_area_tests {
    use super::*;
    use std::ops::Range;
    use std::sync::atomic::AtomicI32;

    /// What a failing read says: an OS error code, or an error with none.
    #[derive(Clone, Copy)]
    enum Failure {
        Os(i32),
        NoCode,
    }

    impl Failure {
        fn error(self) -> io::Error {
            match self {
                Failure::Os(code) => io::Error::from_raw_os_error(code),
                Failure::NoCode => io::Error::other("a failure with no OS code"),
            }
        }
    }

    /// An image file whose reads fail where they touch `faults`, until `cleared`. The failures are noted by
    /// a real [`Source`] (`noter`), as `Disc::open_with` has them noted, so that what the filter of
    /// `Source::note_io_error` lets through is part of the test.
    struct FaultFile {
        file: File,
        faults: Vec<Range<u64>>,
        failure: Failure,
        cleared: AtomicBool,
        hit: AtomicI32,
        noter: Source,
    }

    impl FaultFile {
        fn failing(path: &Path, faults: Vec<Range<u64>>, failure: Failure) -> Arc<FaultFile> {
            let file = File::open(path).unwrap();
            let meta = file.metadata().unwrap();
            let noter = Source::new(0, path, meta.len(), Stamp::of(&file, &meta), false);
            Arc::new(FaultFile {
                file,
                faults,
                failure,
                cleared: AtomicBool::new(false),
                hit: AtomicI32::new(0),
                noter,
            })
        }
    }

    /// What the library reads through: the shared [`FaultFile`], which the test keeps to clear it.
    struct Shared(Arc<FaultFile>);

    impl ReadAt for Shared {
        fn read_at(&self, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
            let this = &self.0;
            let end = pos + buf.len() as u64;
            if !this.cleared.load(Ordering::Relaxed)
                && this.faults.iter().any(|f| pos < f.end && f.start < end)
            {
                this.hit.store(1, Ordering::Relaxed);
                let e = this.failure.error();
                this.noter.note_io_error(&e);
                return Err(e);
            }
            ReadAt::read_at(&this.file, pos, buf)
        }

        fn size(&self) -> io::Result<u64> {
            Ok(self.0.file.metadata()?.len())
        }
    }

    fn images() -> Vec<PathBuf> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images");
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "iso"))
            .collect();
        v.sort();
        v
    }

    /// The images the corpus manifest calls valid.
    fn valid_images() -> Vec<String> {
        let manifest: serde_json::Value = serde_json::from_slice(
            &std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/manifest.json")).unwrap(),
        )
        .unwrap();
        let valid: Vec<String> = manifest["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["category"] == "valid")
            .map(|c| format!("{}.iso", c["id"].as_str().unwrap()))
            .collect();
        assert!(valid.len() > 20, "{} valid images", valid.len());
        valid
    }

    /// The slots of a disc's areas, and the slots of those it lacks, or the error.
    type Opened = Result<(Vec<Slot>, Vec<Slot>), scarletbook::Error>;

    /// Opens `image` with `faults`, as `Disc::open_with` does: the disc and its lost areas, or the error.
    fn open(image: &Path, faults: &[Range<u64>]) -> (Arc<FaultFile>, Opened) {
        open_failing(image, faults, Failure::Os(crate::platform::IO_ERROR))
    }

    /// [`open`] with reads that fail as `failure` says.
    fn open_failing(image: &Path, faults: &[Range<u64>], failure: Failure) -> (Arc<FaultFile>, Opened) {
        let f = FaultFile::failing(image, faults.to_vec(), failure);
        let r =
            open_checked(image, ReadAtReader::new(Shared(f.clone())), || f.noter.io_error(), OnLost::Refuse)
                .map(|c| (c.lib.toc().areas.iter().map(|a| a.slot).collect(), c.missing))
                .map_err(|r| r.error);
        (f, r)
    }

    /// Opens `image` with `faults` once more after they lasted: the areas, those lost, and whether the
    /// open was refused for an area that can be left out.
    fn open_lasting(image: &Path, faults: &[Range<u64>]) -> Result<(Vec<Slot>, Vec<Slot>), bool> {
        open_lasting_as(image, faults, Failure::Os(crate::platform::IO_ERROR))
    }

    /// [`open_lasting`] with reads that fail as `failure` says.
    fn open_lasting_as(
        image: &Path,
        faults: &[Range<u64>],
        failure: Failure,
    ) -> Result<(Vec<Slot>, Vec<Slot>), bool> {
        let f = FaultFile::failing(image, faults.to_vec(), failure);
        open_checked(image, ReadAtReader::new(Shared(f.clone())), || f.noter.io_error(), OnLost::Show)
            .map(|c| {
                (c.lib.toc().areas.iter().map(|a| a.slot).collect(), c.lost.map_or(Vec::new(), |l| l.slots))
            })
            .map_err(|r| r.lost_area)
    }

    /// #1104: a read error that lasted takes only its own area. With both areas or the master table
    /// unreadable there is nothing to show, and the open fails as before.
    #[test]
    fn a_lasting_read_error_takes_only_its_own_area() {
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/dsd-stereo-mch-2048.iso");
        let t = tables(&image).unwrap();
        let (s, mc) = (t.stereo.clone().unwrap(), t.multi.clone().unwrap());
        let (stereo, multi) = (vec![s.0, s.1], vec![mc.0, mc.1]);
        assert_eq!(open_lasting(&image, &[]), Ok((t.slots.clone(), vec![])));
        assert_eq!(open_lasting(&image, &multi), Ok((vec![Slot::TwoChannel], vec![Slot::Multichannel])));
        assert_eq!(open_lasting(&image, &stereo), Ok((vec![Slot::Multichannel], vec![Slot::TwoChannel])));
        assert_eq!(open_lasting(&image, &[&stereo[..], &multi[..]].concat()), Err(false), "both areas");
        assert_eq!(open_lasting(&image, &t.master), Err(false), "the master table");
        // Only the device's own error can show a disc without an area.
        for code in [libc::ESTALE, libc::EACCES, libc::EMFILE] {
            assert_eq!(open_lasting_as(&image, &multi, Failure::Os(code)), Err(false), "error {code}");
        }
    }

    /// The byte ranges of the master copies and of each area's tables in `image`, or none if it is no disc.
    fn tables(image: &Path) -> Option<Tables> {
        let file = File::open(image).ok()?;
        let len = file.metadata().ok()?.len();
        let (format, _) = find_master_toc(&file, len).ok()??;
        let range = |lsn: u32, sectors: u32| {
            let at = u64::from(lsn) * format.stored_size();
            at..at + u64::from(sectors) * format.stored_size()
        };
        let lib = open_library_disc(ReadAtReader::new(file)).ok()?;
        let area = |slot: Slot| {
            let p = lib.toc().master.pointer(slot);
            p.is_used().then(|| {
                (range(p.toc1_lsn, u32::from(p.toc_sectors)), range(p.toc2_lsn, u32::from(p.toc_sectors)))
            })
        };
        Some(Tables {
            master: (0..3)
                .map(|c| range(MASTER_TOC_LSN + c * MASTER_TOC_SECTORS, MASTER_TOC_SECTORS))
                .collect(),
            stereo: area(Slot::TwoChannel),
            multi: area(Slot::Multichannel),
            slots: lib.toc().areas.iter().map(|a| a.slot).collect(),
        })
    }

    struct Tables {
        master: Vec<Range<u64>>,
        stereo: Option<(Range<u64>, Range<u64>)>,
        multi: Option<(Range<u64>, Range<u64>)>,
        slots: Vec<Slot>,
    }

    /// The faults to try on an image with `t`: a name and the ranges.
    fn cases(t: &Tables) -> Vec<(&'static str, Vec<Range<u64>>)> {
        let mut v =
            vec![("master copy 1", vec![t.master[0].clone()]), ("all master copies", t.master.clone())];
        for (name, area) in [("area stereo", &t.stereo), ("area multichannel", &t.multi)] {
            let Some((one, two)) = area else { continue };
            let n: &'static str = if name.ends_with("stereo") { "stereo" } else { "multichannel" };
            v.push((if n == "stereo" { "stereo TOC-1" } else { "multichannel TOC-1" }, vec![one.clone()]));
            v.push((if n == "stereo" { "stereo TOC-2" } else { "multichannel TOC-2" }, vec![two.clone()]));
            v.push((
                if n == "stereo" { "stereo both copies" } else { "multichannel both copies" },
                vec![one.clone(), two.clone()],
            ));
        }
        if let (Some(a), Some(b)) = (&t.stereo, &t.multi) {
            v.push(("both areas", vec![a.0.clone(), a.1.clone(), b.0.clone(), b.1.clone()]));
        }
        v
    }

    /// The acceptance test of #975's second half, over the whole corpus: whatever read error is injected,
    /// the disc is either refused as a passing error (tried again later), or whole, never shown
    /// without an area that is there. After the fault ends, a second open shows every area.
    #[test]
    fn a_read_error_never_leaves_a_disc_without_an_area_that_is_there() {
        // Miri interprets every step: the whole corpus does not end within its time limit there, so it gets one
        // image with both areas (every kind of fault) and the images that are cut short.
        let cut = ["layout-2064-truncated.iso", "truncated-before-toc2.iso", "truncated-in-audio.iso"];
        let whole = "dsd-stereo-mch-2048.iso";
        let (valid, images) = if cfg!(miri) {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images");
            let few = std::iter::once(whole).chain(cut).map(|n| dir.join(n)).collect();
            (vec![whole.to_string()], few)
        } else {
            (valid_images(), images())
        };
        let least = if cfg!(miri) { 8 } else { 100 };
        let mut compared = 0;
        let mut damaged = Vec::new();
        for image in images {
            let Some(t) = tables(&image) else { continue };
            // An intact image is whole, and the trigger does not fire on it.
            let (_, intact) = open(&image, &[]);
            let (slots, lost) = intact.unwrap_or_else(|e| panic!("{}: {e}", image.display()));
            assert_eq!(slots, t.slots);
            let name = image.file_name().unwrap().to_string_lossy().into_owned();
            assert!(
                lost.is_empty() || !valid.contains(&name),
                "{name}: the corpus says it is valid, and it lacks {lost:?}"
            );
            if !lost.is_empty() {
                damaged.push(image.file_name().unwrap().to_string_lossy().into_owned());
                continue;
            }
            for (name, faults) in cases(&t) {
                let (f, r) = open(&image, &faults);
                match r {
                    Ok((got, lost)) => {
                        assert_eq!(
                            got,
                            slots,
                            "{}: {name}: shown without an area, and not refused",
                            image.display()
                        );
                        assert!(lost.is_empty(), "{}: {name}: {lost:?}", image.display());
                    }
                    Err(e) => {
                        assert!(transient(&e), "{}: {name}: not a passing error: {e:?}", image.display())
                    }
                }
                f.cleared.store(true, Ordering::Relaxed);
                let (_, again) = open(&image, &[]);
                let (got, lost) =
                    again.unwrap_or_else(|e| panic!("{}: {name}: second try: {e}", image.display()));
                assert_eq!(
                    (got, lost.is_empty()),
                    (slots.clone(), true),
                    "{}: {name}: second try",
                    image.display()
                );
                compared += 1;
            }
        }
        assert!(compared > least, "only {compared} cases ran");
        // The three images that are cut short on purpose lack an area, whichever library reads them.
        for cut in cut {
            assert!(damaged.iter().any(|d| d == cut), "{cut} lacks no area: {damaged:?}");
        }
    }

    /// One unreadable copy of a table, with the other one good, is served whole (scarletbook 1.5.0 reads
    /// the copy). *Red with scarletbook 1.4.0:* it ends every open at the first read error.
    #[test]
    fn one_unreadable_copy_of_a_table_is_served() {
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/dsd-stereo-mch-2048.iso");
        let t = tables(&image).unwrap();
        let (m, s, mc) = (t.master[0].clone(), t.stereo.clone().unwrap(), t.multi.clone().unwrap());
        for (name, fault) in [
            ("master copy at 510", m),
            ("stereo TOC-1", s.0.clone()),
            ("stereo TOC-2", s.1.clone()),
            ("multichannel TOC-1", mc.0.clone()),
            ("multichannel TOC-2", mc.1.clone()),
        ] {
            let (_, r) = open(&image, &[fault]);
            let (got, lost) = r.unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(got, t.slots, "{name}");
            assert!(lost.is_empty(), "{name}");
        }
    }

    /// Both tables of one area unreadable: the disc is not shown while the error lasts, and whole once it
    /// has ended. The error is a passing one, whichever area it is in.
    #[test]
    fn both_tables_of_an_area_unreadable_is_a_passing_error_until_it_ends() {
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/dsd-stereo-mch-2048.iso");
        let t = tables(&image).unwrap();
        let (s, mc) = (t.stereo.clone().unwrap(), t.multi.clone().unwrap());
        for (name, faults) in [
            ("stereo", vec![s.0.clone(), s.1.clone()]),
            ("multichannel", vec![mc.0.clone(), mc.1.clone()]),
            ("both areas", vec![s.0, s.1, mc.0, mc.1]),
        ] {
            let (f, r) = open(&image, &faults);
            let e = r.err().unwrap_or_else(|| panic!("{name}: shown while the error lasts"));
            assert!(transient(&e), "{name}: {e:?}");
            f.cleared.store(true, Ordering::Relaxed);
            let (_, again) = open(&image, &[]);
            assert_eq!(again.unwrap().0, t.slots, "{name}: second try");
        }
    }

    /// A file that is too short for the table of one area has no read error: the disc is shown at once with
    /// the area it can read, and the lost area is named (the log line is [`Disc::open_with`]'s).
    #[test]
    fn a_file_too_short_for_an_area_table_is_shown_at_once() {
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/dsd-stereo-mch-2048.iso");
        let t = tables(&image).unwrap();
        let cut = t.multi.unwrap().0.start;
        let dir = std::env::temp_dir().join(format!("sacdfs-short-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let short = dir.join("short.iso");
        std::fs::write(&short, &std::fs::read(&image).unwrap()[..usize::try_from(cut).unwrap()]).unwrap();
        let (_, r) = open(&short, &[]);
        std::fs::remove_dir_all(&dir).unwrap();
        let (got, lost) = r.unwrap_or_else(|e| panic!("shown at once: {e:?}"));
        assert_eq!(got, vec![Slot::TwoChannel]);
        assert_eq!(lost, vec![Slot::Multichannel]);
    }

    /// A copy of the stereo-and-multichannel image with the signatures of both of the stereo area's tables
    /// zeroed: both copies can be read, and neither is valid. A damaged disc, not a read error.
    fn without_stereo_signatures() -> (PathBuf, PathBuf, Tables) {
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/dsd-stereo-mch-2048.iso");
        let t = tables(&image).unwrap();
        let mut data = std::fs::read(&image).unwrap();
        let (one, two) = t.stereo.clone().unwrap();
        for at in [one.start, two.start] {
            let at = usize::try_from(at).unwrap();
            // The signature sits at the start of the sector's data; in this 2048-byte layout, the sector.
            data[at..at + 8].fill(0);
        }
        let dir = std::env::temp_dir().join(format!(
            "sacdfs-nosig-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("nosig.iso");
        std::fs::write(&path, data).unwrap();
        (path, dir, t)
    }

    /// An area skipped with only `area-signature-invalid` (both tables read, neither valid) is damage, not a
    /// passing read error: no retry, the disc is shown at once with its readable area.
    #[test]
    fn an_area_with_no_valid_table_and_no_read_error_is_shown_at_once() {
        let (path, dir, _) = without_stereo_signatures();
        let (_, r) = open(&path, &[]);
        std::fs::remove_dir_all(dir).unwrap();
        let (got, missing) = r.unwrap_or_else(|e| panic!("shown at once: {e:?}"));
        assert_eq!(got, vec![Slot::Multichannel]);
        assert_eq!(missing, vec![Slot::TwoChannel]);
    }

    /// The same, when a read error happened elsewhere during the same open (the first master copy, which the
    /// library replaces by its second): still damage. *Red with scarletbook 1.4.0,* which ends the open at
    /// the first read error.
    #[test]
    fn a_read_error_elsewhere_does_not_make_a_damaged_area_a_passing_error() {
        let (path, dir, t) = without_stereo_signatures();
        let (f, r) = open(&path, std::slice::from_ref(&t.master[0]));
        std::fs::remove_dir_all(dir).unwrap();
        let (got, missing) = r.unwrap_or_else(|e| panic!("shown at once: {e:?}"));
        assert_ne!(f.hit.load(Ordering::Relaxed), 0, "no read error happened");
        assert_eq!(got, vec![Slot::Multichannel]);
        assert_eq!(missing, vec![Slot::TwoChannel]);
    }

    /// Both tables of an area unreadable, whatever the kind of the failure: the open is refused with that
    /// error, never shown without the area for good. Whether it is tried again is `transient`'s decision
    /// (the share that went away for good, `ESTALE`, and an error with no code are not passing). Red with
    /// scarletbook 1.4.0 only in the cases where the disc is whole there (none: it refuses all of them).
    #[test]
    fn both_tables_unreadable_refuse_the_open_whatever_the_error() {
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/dsd-stereo-mch-2048.iso");
        let t = tables(&image).unwrap();
        let (one, two) = t.multi.clone().unwrap();
        for (name, failure, passing) in [
            ("EIO", Failure::Os(libc::EIO), true),
            ("ESTALE", Failure::Os(libc::ESTALE), false),
            ("ETIMEDOUT", Failure::Os(libc::ETIMEDOUT), false),
            ("EACCES", Failure::Os(libc::EACCES), false),
            ("no OS code", Failure::NoCode, false),
        ] {
            let (f, r) = open_failing(&image, &[one.clone(), two.clone()], failure);
            assert_ne!(f.hit.load(Ordering::Relaxed), 0, "{name}: no read error happened");
            let e = r.expect_err(&format!("{name}: the disc is shown without the area"));
            assert_eq!(transient(&e), passing, "{name}: {e:?}");
        }
    }

    /// `io_cause` finds the I/O error of a library error that has it as its source (scarletbook 1.5.0 after
    /// a failed read), and `transient` follows. Works with 1.4.0 too: the error is `Error::Io` there.
    #[test]
    fn the_io_error_of_a_wrapped_library_error_is_found() {
        let e = scarletbook::Error::Io(io::Error::from_raw_os_error(libc::EIO));
        assert_eq!(io_cause(&e).and_then(io::Error::raw_os_error), Some(libc::EIO));
        assert!(transient(&e));
        let e = scarletbook::Error::Io(io::Error::from_raw_os_error(libc::ESTALE));
        assert_eq!(io_cause(&e).and_then(io::Error::raw_os_error), Some(libc::ESTALE));
        assert!(!transient(&e));
    }
}
