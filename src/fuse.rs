// SPDX-License-Identifier: GPL-3.0-or-later

//! The Linux FUSE front end: requests from the kernel, through fuser, answered by the core
//! ([`crate::vfs::Volume`], #22).
//!
//! Each callback converts fuser's types and hands the request, with its reply, to the core,
//! which answers on fuser's thread what is in memory and moves the rest to its request
//! threads, under the watchdog. What is left here is FUSE's own: `INIT`, the kernel's caching
//! flags, the decoding of open flags and access masks, extended attributes, and the errno of
//! each core error.
//!
//! Every callback that calls the core runs under `guarded` (#389): fuser 0.18 doesn't catch
//! panics, and a panic on one of its threads ends the session, which takes the mount down for
//! everyone. A callback that panics is answered `EIO` and logged instead, and the mount stays.

use std::ffi::OsStr;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use fuser::{
    AccessFlags, Config, Errno, FileAttr, FileHandle, FileType, Filesystem, FopenFlags, Generation, INodeNo,
    InitFlags, KernelConfig, LockOwner, OpenAccMode, OpenFlags, ReplyAttr, ReplyData, ReplyDirectory,
    ReplyDirectoryPlus, ReplyEmpty, ReplyEntry, ReplyOpen, ReplyStatfs, ReplyXattr, Request, RequestId,
    Session,
};

use crate::engine::Engine;
use crate::tree::Tree;
use crate::vfs::{
    self, Access, Attr, Caching, DataReply, DirOpen, Kind, Listing, ListingPlus, Lookup, Opened, Reply,
    Volume,
};
use crate::watchdog::{Fail, Watchdog};

pub use crate::vfs::MAX_READ;

/// The errno for a core error.
fn errno(e: vfs::Error) -> Errno {
    match e {
        vfs::Error::NotFound => Errno::ENOENT,
        vfs::Error::NoMemory => Errno::ENOMEM,
        vfs::Error::NotDir => Errno::ENOTDIR,
        vfs::Error::IsDir => Errno::EISDIR,
        vfs::Error::ReadOnly => Errno::EROFS,
        vfs::Error::Access => Errno::EACCES,
        vfs::Error::Stale => Errno::ESTALE,
        vfs::Error::BadHandle => Errno::EBADF,
        vfs::Error::Io => Errno::EIO,
        vfs::Error::Os(n) => Errno::from_i32(n),
    }
}

macro_rules! fail_impl {
    ($($t:ty),*) => {$(
        impl Fail for $t {
            fn fail(self, err: vfs::Error) {
                self.error(errno(err));
            }
        }
    )*};
}
fail_impl!(ReplyAttr, ReplyData, ReplyDirectory, ReplyDirectoryPlus, ReplyEmpty, ReplyEntry, ReplyOpen);

fn file_type(kind: Kind) -> FileType {
    match kind {
        Kind::Dir => FileType::Directory,
        Kind::File => FileType::RegularFile,
    }
}

fn file_attr(a: &Attr) -> FileAttr {
    FileAttr {
        ino: INodeNo(a.ino),
        size: a.size,
        blocks: a.blocks,
        atime: a.atime,
        mtime: a.mtime,
        ctime: a.ctime,
        crtime: a.crtime,
        kind: file_type(a.kind),
        perm: a.perm,
        nlink: a.nlink,
        uid: a.uid,
        gid: a.gid,
        rdev: 0,
        blksize: a.blksize,
        flags: 0,
    }
}

/// The attributes of a negative entry: only the inode number 0 counts.
fn negative_attr() -> FileAttr {
    let t = SystemTime::UNIX_EPOCH;
    FileAttr {
        ino: INodeNo(0),
        size: 0,
        blocks: 0,
        atime: t,
        mtime: t,
        ctime: t,
        crtime: t,
        kind: FileType::RegularFile,
        perm: 0,
        nlink: 0,
        uid: 0,
        gid: 0,
        rdev: 0,
        blksize: 0,
        flags: 0,
    }
}

impl Reply<Lookup> for ReplyEntry {
    fn reply(self, r: Result<Lookup, vfs::Error>) {
        match r {
            Ok(Lookup::Found(e)) => self.entry(&e.ttl, &file_attr(&e.attr), Generation(e.kernel_generation)),
            // Inode 0 is a negative entry, which the kernel caches for the TTL (#61).
            Ok(Lookup::Missing { ttl }) => self.entry(&ttl, &negative_attr(), Generation(0)),
            Err(e) => self.error(errno(e)),
        }
    }
}

impl Reply<(Duration, Attr)> for ReplyAttr {
    fn reply(self, r: Result<(Duration, Attr), vfs::Error>) {
        match r {
            Ok((ttl, attr)) => self.attr(&ttl, &file_attr(&attr)),
            Err(e) => self.error(errno(e)),
        }
    }
}

/// A file's handle: the kernel keeps its cached pages at the next open, as the files never
/// change but for their tags (#1115); folder art's are dropped at each open (#631), and with its
/// source found changed at the open, read as it is, past the size the kernel knows (#628).
impl Reply<Opened> for ReplyOpen {
    fn reply(self, r: Result<Opened, vfs::Error>) {
        match r {
            Ok(Opened { fh, caching: Caching::Keep }) => {
                self.opened(FileHandle(fh), FopenFlags::FOPEN_KEEP_CACHE)
            }
            Ok(Opened { fh, caching: Caching::Drop }) => self.opened(FileHandle(fh), FopenFlags::empty()),
            Ok(Opened { fh, caching: Caching::Direct }) => {
                self.opened(FileHandle(fh), FopenFlags::FOPEN_DIRECT_IO)
            }
            Err(e) => self.error(errno(e)),
        }
    }
}

/// A folder's handle: the kernel caches every listing (#205), and keeps it at an open only
/// while the core says it is still the folder's.
impl Reply<DirOpen> for ReplyOpen {
    fn reply(self, r: Result<DirOpen, vfs::Error>) {
        match r {
            Ok(DirOpen::Keep) => {
                self.opened(FileHandle(0), FopenFlags::FOPEN_KEEP_CACHE | FopenFlags::FOPEN_CACHE_DIR)
            }
            Ok(DirOpen::Renew) => self.opened(FileHandle(0), FopenFlags::FOPEN_CACHE_DIR),
            // Neither read from the kernel's cache nor written to it.
            Ok(DirOpen::Bypass) => self.opened(FileHandle(0), FopenFlags::empty()),
            Err(e) => self.error(errno(e)),
        }
    }
}

impl Reply<()> for ReplyEmpty {
    fn reply(self, r: Result<(), vfs::Error>) {
        match r {
            Ok(()) => self.ok(),
            Err(e) => self.error(errno(e)),
        }
    }
}

impl DataReply for ReplyData {
    fn data(self, data: &[u8]) {
        ReplyData::data(self, data);
    }
}

/// A `readdir` reply and the position it starts at.
struct Dir(ReplyDirectory, u64);

impl Fail for Dir {
    fn fail(self, err: vfs::Error) {
        self.0.error(errno(err));
    }
}

impl Reply<Listing> for Dir {
    fn reply(self, r: Result<Listing, vfs::Error>) {
        let Dir(mut reply, offset) = self;
        let listing = match r {
            Ok(l) => l,
            Err(e) => return reply.error(errno(e)),
        };
        for (next, ino, kind, name) in listing.entries(offset) {
            if reply.add(INodeNo(ino), next, file_type(kind), name) {
                break;
            }
        }
        reply.ok();
    }
}

impl Reply<ListingPlus> for ReplyDirectoryPlus {
    fn reply(mut self, r: Result<ListingPlus, vfs::Error>) {
        let entries = match r {
            Ok(entries) => entries,
            Err(e) => return self.error(errno(e)),
        };
        for (next, name, e) in &entries {
            let attr = file_attr(&e.attr);
            if self.add(attr.ino, *next, name, &e.ttl, &attr, Generation(e.kernel_generation)) {
                break;
            }
        }
        self.ok();
    }
}

/// Runs the work of a callback, `op`, so that a panic in it doesn't end the session (#389).
///
/// *How the request is answered:* the callback's reply was moved into `work`, and is dropped
/// unsent as the panic unwinds. fuser answers a reply dropped unsent with `EIO` (and logs a
/// warning with the request's number), so the guard needn't, and mustn't, answer it again.
/// The panic's own message goes to standard error through the panic hook, as on every thread.
///
/// *Why `AssertUnwindSafe`:* the core's locks are taken with `unwrap_or_else(into_inner)`, so a
/// lock poisoned by the panic stays usable. The panic may leave a cache entry half-made; the
/// request threads (`vfs/workers.rs`) accept the same risk for the jobs they run, rather than
/// end the mount for every client.
fn guarded(op: &'static str, work: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(work)).is_err() {
        log::error!("a {op} request panicked: answered EIO; the mount stays up");
    }
}

/// Whether the kernel `release` (as `uname -r` prints it) may keep serving a cached listing
/// after an open without `FOPEN_KEEP_CACHE` (#326). Linux 6.9 stopped dropping it (commit
/// 7de64d521bf9) and 6.13 does so again (03f275adb8fb). Some 6.12 kernels have the fix too,
/// others do not (RHEL 10.3), and neither the release nor the FUSE version tells them apart.
pub fn keeps_old_listings(release: &str) -> bool {
    let mut parts = release.split(|c: char| !c.is_ascii_digit()).map(str::parse::<u32>);
    matches!((parts.next(), parts.next()), (Some(Ok(6)), Some(Ok(9..=12))))
}

/// Mounts `fs` at `mountpoint`, and lets its core tell the kernel to ask for a file's size and times
/// again (#1115). A filesystem mounted without this reads files whose tags changed past the kernel's
/// cache.
///
/// The offset -1 leaves the file's cached pages alone. *Why:* dropping them waits for reads in
/// progress, and the core calls this while it answers an open; the kernel drops them at that open.
pub fn mount(fs: SacdFs, mountpoint: &Path, config: &Config) -> io::Result<Session<SacdFs>> {
    let notices = fs.volume.notices();
    let session = Session::new(fs, mountpoint, config)?;
    let notifier = session.notifier();
    notices.connect(move |ino| match notifier.inval_inode(INodeNo(ino), -1, 0) {
        Ok(()) => true,
        Err(e) => {
            log::debug!("inode {ino}: the kernel did not take the notice of a change: {e}");
            false
        }
    });
    Ok(session)
}

/// The filesystem, as fuser sees it.
#[derive(Debug)]
pub struct SacdFs {
    volume: Volume,
    /// Tests only: the callback that panics, to test `guarded`.
    #[cfg(test)]
    panic_in: Arc<std::sync::Mutex<Option<&'static str>>>,
}

impl SacdFs {
    /// A filesystem showing `tree`, decoding with `engine`: see [`Volume::new`].
    pub fn new(
        tree: Arc<Tree>,
        engine: Arc<Engine>,
        request_threads: usize,
        uid: u32,
        gid: u32,
    ) -> io::Result<Self> {
        let volume = Volume::new(tree, engine, request_threads, uid, gid)?;
        let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        if keeps_old_listings(&release) {
            log::debug!("kernel {}: folders that change are listed past its cache", release.trim());
            volume.listings_stay_cached();
        }
        Ok(SacdFs {
            volume,
            #[cfg(test)]
            panic_in: Arc::default(),
        })
    }

    /// The same filesystem, failing a request that waits longer than `timeout`: see
    /// [`Volume::with_request_timeout`].
    pub fn with_request_timeout(self, timeout: Option<Duration>) -> io::Result<Self> {
        Ok(SacdFs {
            volume: self.volume.with_request_timeout(timeout)?,
            #[cfg(test)]
            panic_in: self.panic_in,
        })
    }

    /// The watchdog.
    pub fn watchdog(&self) -> &Watchdog {
        self.volume.watchdog()
    }

    /// The core this front end calls.
    pub fn volume(&self) -> &Volume {
        &self.volume
    }

    /// Tests only: panics if `op` is the callback the test chose.
    #[cfg(test)]
    #[allow(clippy::panic)]
    fn test_hook(&self, op: &'static str) {
        if *self.panic_in.lock().unwrap_or_else(|p| p.into_inner()) == Some(op) {
            panic!("test hook: {op} panics");
        }
    }

    #[cfg(not(test))]
    fn test_hook(&self, _op: &'static str) {}
}

impl Filesystem for SacdFs {
    fn init(&mut self, _req: &Request, config: &mut KernelConfig) -> io::Result<()> {
        if let Err(nearest) = config.set_max_readahead(MAX_READ) {
            let _ = config.set_max_readahead(nearest);
        }
        let _ = config.set_max_background(64);
        // Listings with attributes when the kernel sees lookups follow listings (#205).
        if let Err(missing) =
            config.add_capabilities(InitFlags::FUSE_DO_READDIRPLUS | InitFlags::FUSE_READDIRPLUS_AUTO)
        {
            log::info!("the kernel offers no readdirplus ({missing:?})");
        }
        // Lets the kernel NFS server export the mount: it then looks up `.` and `..` of
        // inode numbers from file handles, which the tree finds again after a restart.
        if let Err(missing) = config.add_capabilities(InitFlags::FUSE_EXPORT_SUPPORT) {
            log::info!("the kernel offers no FUSE export support ({missing:?}): no NFS export");
        }
        // The kernel answers POSIX ACL reads (system.posix_acl_access, _default) with "no
        // ACL" (ENODATA) instead of "not supported" on kernels before 6.2 (#439). NFS-Ganesha
        // reads the ACL of every file it serves and fails the request on EOPNOTSUPP. The
        // kernel then asks getxattr below, whose ENOSYS it remembers, so nothing more reaches
        // sacdfs; the mount already checks modes itself (default_permissions).
        if let Err(missing) = config.add_capabilities(InitFlags::FUSE_POSIX_ACL) {
            log::info!("the kernel offers no FUSE POSIX ACL support ({missing:?})");
        }
        Ok(())
    }

    // No interrupts: a request runs to its end, and the kernel, told so once (ENOSYS), sends no
    // more of them. fuser's default gives the same answer, with a warning in the log.
    fn interrupt(&self, _req: &Request, _unique: RequestId) -> Result<(), Errno> {
        Err(Errno::ENOSYS)
    }

    fn lookup(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEntry) {
        guarded("lookup", || {
            self.test_hook("lookup");
            self.volume.lookup(parent.0, name, reply);
        });
    }

    fn getattr(&self, _req: &Request, ino: INodeNo, fh: Option<FileHandle>, reply: ReplyAttr) {
        guarded("getattr", || {
            self.test_hook("getattr");
            self.volume.getattr(ino.0, fh.map(|f| f.0), reply);
        });
    }

    fn open(&self, req: &Request, ino: INodeNo, flags: OpenFlags, _kill_suid_gid: bool, reply: ReplyOpen) {
        if flags.acc_mode() != OpenAccMode::O_RDONLY {
            reply.error(errno(vfs::Error::ReadOnly));
            return;
        }
        guarded("open", || self.volume.open_by(ino.0, req.pid(), reply));
    }

    fn read(
        &self,
        _req: &Request,
        ino: INodeNo,
        fh: FileHandle,
        offset: u64,
        size: u32,
        _flags: OpenFlags,
        _lock_owner: Option<LockOwner>,
        reply: ReplyData,
    ) {
        guarded("read", || self.volume.read(ino.0, fh.0, offset, size, reply));
    }

    fn flush(
        &self,
        _req: &Request,
        _ino: INodeNo,
        _fh: FileHandle,
        _lock_owner: LockOwner,
        reply: ReplyEmpty,
    ) {
        reply.ok();
    }

    fn release(
        &self,
        _req: &Request,
        _ino: INodeNo,
        fh: FileHandle,
        _flags: OpenFlags,
        _lock_owner: Option<LockOwner>,
        _flush: bool,
        reply: ReplyEmpty,
    ) {
        guarded("release", || {
            self.volume.release(fh.0);
            reply.ok();
        });
    }

    fn opendir(&self, _req: &Request, ino: INodeNo, _flags: OpenFlags, reply: ReplyOpen) {
        guarded("opendir", || self.volume.opendir(ino.0, reply));
    }

    fn readdir(&self, _req: &Request, ino: INodeNo, _fh: FileHandle, offset: u64, reply: ReplyDirectory) {
        guarded("readdir", || {
            self.test_hook("readdir");
            self.volume.readdir(ino.0, Dir(reply, offset));
        });
    }

    /// A listing with each entry's attributes (#205), so that a server listing a folder and
    /// then looking at each entry (Samba, NFS-Ganesha, `ls -l`) costs one request per page of
    /// names instead of one more per name. The kernel asks for it when it sees lookups
    /// follow a listing (`FUSE_READDIRPLUS_AUTO`), else for a plain `readdir`.
    fn readdirplus(
        &self,
        _req: &Request,
        ino: INodeNo,
        _fh: FileHandle,
        offset: u64,
        reply: ReplyDirectoryPlus,
    ) {
        guarded("readdirplus", || {
            self.test_hook("readdir");
            self.volume.readdir_plus(ino.0, offset, reply);
        });
    }

    fn access(&self, _req: &Request, ino: INodeNo, mask: AccessFlags, reply: ReplyEmpty) {
        let want =
            Access { write: mask.contains(AccessFlags::W_OK), execute: mask.contains(AccessFlags::X_OK) };
        guarded("access", || self.volume.access(ino.0, want, reply));
    }

    // No extended attributes (#174, docs/design.md). getxattr: ENOSYS, which the kernel
    // remembers for the whole mount (#61) and then answers every later call itself, with
    // EOPNOTSUPP (ENODATA for the POSIX ACL names, with FUSE_POSIX_ACL in `init`). ENODATA is an answer about one file: Samba asked it again for every open
    // (security.capability, the POSIX ACL names), about 3.4 times per file in a Roon scan.
    // listxattr: an empty list, not ENOSYS. NFS-Ganesha forwards an NFSv4.2 client's
    // LISTXATTRS here and passes EOPNOTSUPP on as NFS4ERR_NOTSUPP, which the Linux NFS client
    // shows as "Unknown error 524" on every `ls -l`. Each `ls -l` entry costs one LISTXATTR,
    // answered here without touching the tree.
    fn getxattr(&self, _req: &Request, _ino: INodeNo, _name: &OsStr, _size: u32, reply: ReplyXattr) {
        reply.error(Errno::ENOSYS);
    }

    fn listxattr(&self, _req: &Request, _ino: INodeNo, size: u32, reply: ReplyXattr) {
        if size == 0 {
            reply.size(0);
        } else {
            reply.data(&[]);
        }
    }

    /// The volume's size: see [`Volume::statfs`].
    fn statfs(&self, _req: &Request, _ino: INodeNo, reply: ReplyStatfs) {
        guarded("statfs", || {
            self.test_hook("statfs");
            let s = self.volume.statfs();
            reply.statfs(s.blocks, 0, 0, s.files, 0, s.bsize, s.namelen, s.frsize);
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::os::unix::fs::MetadataExt;
    use std::process::Command;

    use fuser::MountOption;

    use super::*;
    use crate::tree::SourceDir;

    #[test]
    fn the_kernels_that_keep_old_listings_are_known_by_their_release() {
        for r in ["6.9.0", "6.10.14-200.fc40.x86_64", "6.12.0-264.14.1.el10_3.x86_64\n", "6.12"] {
            assert!(keeps_old_listings(r), "{r}");
        }
        for r in [
            "6.8.0-31-generic",
            "6.13.0",
            "6.1.0",
            "5.12.0",
            "7.3.6-300.fc45.x86_64",
            "3.4.26",
            "16.9",
            "6",
            "",
        ] {
            assert!(!keeps_old_listings(r), "{r}");
        }
    }

    fn fuse_available() -> bool {
        let ok = Path::new("/dev/fuse").exists()
            && Command::new("fusermount3").arg("-V").output().is_ok_and(|o| o.status.success());
        if !ok && std::env::var_os("SACDFS_FUSE_TESTS").is_some_and(|v| v == "1") {
            panic!("SACDFS_FUSE_TESTS=1 but /dev/fuse or fusermount3 is missing");
        }
        ok
    }

    /// A panic in a callback answered on fuser's thread fails that request with `EIO`, and the
    /// mount keeps answering (#389). Before, the panic ended fuser's session: the mount was gone.
    #[test]
    fn a_panic_in_an_inline_callback_fails_the_request_and_keeps_the_mount() {
        if !fuse_available() {
            eprintln!("SKIPPED a_panic_in_an_inline_callback_fails_the_request_and_keeps_the_mount: no FUSE");
            return;
        }
        let source = tempfile::tempdir().unwrap();
        let tree = Arc::new(Tree::new(SourceDir::scan(source.path()).unwrap()));
        let engine = Arc::new(Engine::new(1, 1 << 20).unwrap());
        let meta = std::fs::metadata(source.path()).unwrap();
        let (uid, gid) = (meta.uid(), meta.gid());
        let fs = SacdFs::new(tree, engine, 4, uid, gid).unwrap().with_request_timeout(None).unwrap();
        let panic_in = fs.panic_in.clone();
        let at = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.mount_options = vec![MountOption::RO, MountOption::FSName("sacdfs-test".to_owned())];
        config.n_threads = Some(1);
        let session = Session::new(fs, at.path(), &config).unwrap().spawn().unwrap();
        let set = |op| *panic_in.lock().unwrap() = op;
        let mp = at.path().to_owned();
        // Runs `op` on the mount, failing the test (and detaching the mount) if it doesn't
        // answer: a panic that escaped would have ended the session, leaving requests hanging.
        let on_mount = |what: &str, op: fn(&Path) -> io::Result<()>| -> io::Result<()> {
            let (tx, rx) = std::sync::mpsc::channel();
            let p = mp.clone();
            std::thread::spawn(move || tx.send(op(&p)));
            let r = rx.recv_timeout(Duration::from_secs(10));
            if r.is_err() {
                let _ = Command::new("fusermount3").arg("-uz").arg(&mp).status();
            }
            r.unwrap_or_else(|_| panic!("{what}: the mount stopped answering"))
        };
        let eio = |r: io::Result<()>, what: &str| {
            let e = r.expect_err(what);
            assert_eq!(e.raw_os_error(), Some(libc::EIO), "{what}: {e}");
        };
        fn statfs(p: &Path) -> io::Result<()> {
            nix::sys::statvfs::statvfs(p).map(drop).map_err(io::Error::from)
        }
        fn lookup(p: &Path) -> io::Result<()> {
            std::fs::metadata(p.join("a")).map(drop)
        }
        fn list(p: &Path) -> io::Result<()> {
            std::fs::read_dir(p).and_then(|mut d| d.try_for_each(|e| e.map(drop)))
        }

        // Each with one fuser thread, so that a panic that escaped would end the session.
        set(Some("statfs"));
        eio(on_mount("statfs", statfs), "statfs");
        set(None);
        on_mount("statfs after", statfs).unwrap();

        set(Some("lookup"));
        eio(on_mount("lookup", lookup), "lookup");
        set(None);
        // Answered, and by the tree: there is no such file (and nothing cached a failure).
        let e = on_mount("lookup after", lookup).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::ENOENT), "{e}");

        set(Some("readdir"));
        eio(on_mount("readdir", list), "readdir");
        set(None);
        on_mount("readdir after", list).unwrap();

        // Still the same session, still answering, and the other callbacks too.
        on_mount("statfs at the end", statfs).unwrap();
        on_mount("access", |p| {
            nix::unistd::access(p, nix::unistd::AccessFlags::R_OK).map_err(io::Error::from)
        })
        .unwrap();
        session.umount_and_join().unwrap();
    }
}
