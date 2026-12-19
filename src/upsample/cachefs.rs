// SPDX-License-Identifier: GPL-3.0-or-later

//! The cache folder, as the cache sees it: a handle on one directory and a few operations
//! relative to it. Nothing here builds a path string from the cache root after the root is open.
//!
//! **Why:** the process that parses hostile disc images WRITES files here, and runs with
//! more rights than the user whose folder it is (it can have DAC_OVERRIDE). A planted symlink
//! or foreign file in the cache folder must be refused, never followed and never deleted
//! through. So (Security Auditor's point 1):
//! - the root is opened once, as a directory descriptor, with `O_NOFOLLOW`, and must be owned by
//!   the daemon's user with no access for others (mode 0700);
//! - every create, open, rename and unlink is `openat`/`renameat`/`unlinkat` relative to it, with
//!   `O_NOFOLLOW`; the unfinished file is created with `O_EXCL` and mode 0600;
//! - a name is `<64 hex digits>` and one of the suffixes below, checked here again: the names
//!   come from a hash, never from the image (point 2);
//! - a file that is opened must be a regular file owned by the daemon's user (a planted FIFO,
//!   device, directory or someone else's file is refused; the open is non-blocking so that a
//!   FIFO cannot hold a thread);
//! - what is not ours (another owner, not a regular file, a symlink, another name) is listed as
//!   foreign and left alone: it is logged by the caller and never removed.
//!
//! **Windows: ON by default (feature `win-cachefs`, #450).** The tests of `cachefs_windows.rs` pass on
//! Windows; with the feature off (`--no-default-features`) Windows refuses the view.
//! What the code does: the same interface over a directory handle opened once
//! (`CreateFileW` semantics with `FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT`; the
//! owner compared with the process's token, and the folder's access list read: it must exist and
//! allow only this user, Owner Rights, SYSTEM and Administrators); entries opened relative to that
//! handle with `NtCreateFile` (`RootDirectory` set) and `FILE_OPEN_REPARSE_POINT`, refusing any
//! file whose attributes carry `FILE_ATTRIBUTE_REPARSE_POINT` (symlinks, junctions, mount points),
//! the unfinished file created with `FILE_CREATE` and an explicit owner-only security descriptor;
//! rename by `FileRenameInfoEx` (by the folder's full path: the call refuses a root handle); removal by
//! `FILE_DISPOSITION_FLAG_DELETE` on a handle opened with `FILE_OPEN_REPARSE_POINT` (never through a
//! path); no folder flush (NTFS logs renames; the cache flushes the files); free space from
//! `GetDiskFreeSpaceExW` on the root.
//! macOS has `openat`, `renameat`, `unlinkat`, `fstatat`, `fsync` and `fstatfs` (use `F_FULLFSYNC`
//! where the file system supports it): the Unix code below applies, with `fstatfs` instead of
//! `fstatvfs` for the free space.

use std::fs::File;
use std::io;
use std::path::Path;

/// The suffixes of the cache's files.
pub const DATA: &str = "dsf";
pub const PART: &str = "part";
pub const SUM: &str = "sum";

/// What the cache folder holds that the cache made: the key, the suffix and the size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub key: String,
    pub suffix: &'static str,
    pub size: u64,
    pub mtime: std::time::SystemTime,
}

/// What the cache folder holds that is not the cache's: left alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreign {
    pub name: String,
    pub why: &'static str,
}

/// Whether `key` is a cache key: 64 lower-case hex digits.
pub fn is_key(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `KEY.SUFFIX`, refusing anything else (the file name never comes from an image).
pub fn name(key: &str, suffix: &str) -> io::Result<String> {
    if !is_key(key) || ![DATA, PART, SUM].contains(&suffix) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a cache file name"));
    }
    Ok(format!("{key}.{suffix}"))
}

/// Reads at `offset` without moving any file position (`pread`; on Windows `seek_read`, which does
/// move the position of the handle: the cache never shares a handle between positions).
pub fn read_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_at(file, buf, offset)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::FileExt::seek_read(file, buf, offset)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (file, buf, offset);
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Fills `buf` from `offset`.
pub fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    fill(buf, offset, |b, at| read_at(file, b, at))
}

/// Calls `read` until `buf` is full: after a short read it goes on behind it, after an interrupted one it asks again.
fn fill(
    mut buf: &mut [u8],
    mut offset: u64,
    mut read: impl FnMut(&mut [u8], u64) -> io::Result<usize>,
) -> io::Result<()> {
    while !buf.is_empty() {
        match read(buf, offset) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            Ok(n) => {
                buf = &mut buf[n..];
                offset += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Writes all of `buf` at `offset`.
pub fn write_all_at(file: &File, buf: &[u8], offset: u64) -> io::Result<()> {
    drain(buf, offset, |b, at| {
        #[cfg(unix)]
        {
            std::os::unix::fs::FileExt::write_at(file, b, at)
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::FileExt::seek_write(file, b, at)
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (file, b, at);
            Err(io::Error::from(io::ErrorKind::Unsupported))
        }
    })
}

/// Calls `write` until all of `buf` is written: after a short write it goes on behind it, after an interrupted one it tries again.
fn drain(
    mut buf: &[u8],
    mut offset: u64,
    mut write: impl FnMut(&[u8], u64) -> io::Result<usize>,
) -> io::Result<()> {
    while !buf.is_empty() {
        match write(buf, offset) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
            Ok(n) => {
                buf = &buf[n..];
                offset += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    /// The cache folder, open.
    #[derive(Debug)]
    pub struct CacheDir {
        fd: OwnedFd,
    }

    fn cname(name: &str) -> io::Result<CString> {
        // The names are checked by `name`; this is the last line against a `/`, `..` or NUL.
        if name.is_empty() || name.contains(['/', '\0']) || name == "." || name == ".." {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file name"));
        }
        CString::new(name).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "not a file name"))
    }

    /// The calling thread's `errno`.
    fn errno_location() -> *mut libc::c_int {
        #[cfg(any(target_os = "linux", target_os = "android", target_os = "emscripten"))]
        // SAFETY: returns the address of this thread's errno; no preconditions.
        #[allow(unsafe_code)]
        unsafe {
            libc::__errno_location()
        }
        #[cfg(not(any(target_os = "linux", target_os = "android", target_os = "emscripten")))]
        // SAFETY: as above (the BSDs and macOS name it `__error`).
        #[allow(unsafe_code)]
        unsafe {
            libc::__error()
        }
    }

    #[allow(unsafe_code)]
    fn euid() -> u32 {
        // SAFETY: geteuid has no preconditions and cannot fail.
        unsafe { libc::geteuid() }
    }

    impl CacheDir {
        /// Opens (creating, with mode 0700, if `create`) the folder `path`, and refuses it unless it
        /// is a directory owned by this process's user that nobody else can enter. A symlink as
        /// `path` itself is refused: the caller canonicalizes the configured path first.
        #[allow(unsafe_code)]
        pub fn open(path: &Path, create: bool) -> io::Result<CacheDir> {
            use std::os::unix::ffi::OsStrExt;
            let c = CString::new(path.as_os_str().as_bytes()).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidInput, "the cache path holds a NUL byte")
            })?;
            let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
            // SAFETY: a NUL-terminated path; the result is checked.
            let mut fd = unsafe { libc::open(c.as_ptr(), flags) };
            if fd < 0 && create && io::Error::last_os_error().kind() == io::ErrorKind::NotFound {
                // SAFETY: as above; mkdir with mode 0700 (the umask can only narrow it).
                if unsafe { libc::mkdir(c.as_ptr(), 0o700) } != 0 {
                    let e = io::Error::last_os_error();
                    if e.kind() != io::ErrorKind::AlreadyExists {
                        return Err(e);
                    }
                }
                // SAFETY: as above.
                fd = unsafe { libc::open(c.as_ptr(), flags) };
            }
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: open returned a new descriptor that nothing else owns.
            let fd = unsafe { OwnedFd::from_raw_fd(fd) };
            let st = fstat(fd.as_raw_fd())?;
            if st.st_mode & libc::S_IFMT != libc::S_IFDIR || st.st_uid != euid() || st.st_mode & 0o077 != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "{}: the cache folder must be a directory owned by the user sacdfs runs as, with mode 0700 \
                         (it is owned by uid {} with mode {:04o})",
                        path.display(),
                        st.st_uid,
                        st.st_mode & 0o7777
                    ),
                ));
            }
            Ok(CacheDir { fd })
        }

        /// Lists the folder: what the cache made, and what it did not (never touched).
        #[allow(unsafe_code)]
        pub fn list(&self) -> io::Result<(Vec<Found>, Vec<Foreign>)> {
            // SAFETY: dup of a descriptor we own; fdopendir takes ownership of the copy.
            let dup = unsafe { libc::dup(self.fd.as_raw_fd()) };
            if dup < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: a valid directory descriptor.
            let dir = unsafe { libc::fdopendir(dup) };
            if dir.is_null() {
                let e = io::Error::last_os_error();
                // SAFETY: fdopendir failed, so the descriptor is still ours to close.
                unsafe { libc::close(dup) };
                return Err(e);
            }
            // SAFETY: a valid DIR*; the copy shares its position with our descriptor, so start over.
            unsafe { libc::rewinddir(dir) };
            let mut names = Vec::new();
            let mut failed = None;
            loop {
                // readdir returns null at the end AND on an error; only errno tells them apart,
                // so clear it first (a short listing must never pass for a whole folder).
                // SAFETY: errno is this thread's own.
                unsafe { *errno_location() = 0 };
                // SAFETY: a valid DIR*; readdir returns null at the end or on an error.
                let ent = unsafe { libc::readdir(dir) };
                // SAFETY: a null result is None; otherwise the entry stays valid until the next readdir.
                let Some(ent) = (unsafe { ent.as_ref() }) else {
                    // SAFETY: as above.
                    let e = unsafe { *errno_location() };
                    if e != 0 {
                        failed = Some(io::Error::from_raw_os_error(e));
                    }
                    break;
                };
                // SAFETY: d_name is a NUL-terminated name inside the entry just returned.
                let n = unsafe { std::ffi::CStr::from_ptr(ent.d_name.as_ptr()) }.to_bytes().to_vec();
                if n != b"." && n != b".." {
                    names.push(n);
                }
            }
            // SAFETY: closing the stream (and with it the duplicated descriptor).
            unsafe { libc::closedir(dir) };
            if let Some(e) = failed {
                return Err(e);
            }
            let (mut found, mut foreign) = (Vec::new(), Vec::new());
            for raw in names {
                let shown = String::from_utf8_lossy(&raw).into_owned();
                let parsed = std::str::from_utf8(&raw).ok().and_then(|n| {
                    let (key, suffix) = n.split_once('.')?;
                    let suffix = [DATA, PART, SUM].into_iter().find(|s| *s == suffix)?;
                    is_key(key).then(|| (key.to_owned(), suffix))
                });
                let Some((key, suffix)) = parsed else {
                    foreign.push(Foreign { name: shown, why: "not a cache file name" });
                    continue;
                };
                match self.stat(&format!("{key}.{suffix}")) {
                    Ok(st) if st.st_mode & libc::S_IFMT != libc::S_IFREG => {
                        foreign.push(Foreign {
                            name: shown,
                            why: "not a regular file (a link, folder or special file)",
                        });
                    }
                    Ok(st) if st.st_uid != euid() => {
                        foreign.push(Foreign { name: shown, why: "owned by another user" });
                    }
                    Ok(st) => found.push(Found {
                        key,
                        suffix,
                        size: st.st_size as u64,
                        mtime: std::time::UNIX_EPOCH
                            + std::time::Duration::new(
                                st.st_mtime.max(0) as u64,
                                st.st_mtime_nsec.clamp(0, 999_999_999) as u32,
                            ),
                    }),
                    Err(e) => {
                        let _ = e;
                        foreign.push(Foreign { name: shown, why: "cannot be examined" });
                    }
                }
            }
            Ok((found, foreign))
        }

        #[allow(unsafe_code)]
        fn stat(&self, name: &str) -> io::Result<libc::stat> {
            let c = cname(name)?;
            // SAFETY: an all-zero `stat` is a valid value for fstatat to fill.
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            // SAFETY: a valid directory descriptor, a NUL-terminated name and a stat to fill; a symlink
            // is described, not followed.
            let r = unsafe {
                libc::fstatat(self.fd.as_raw_fd(), c.as_ptr(), &raw mut st, libc::AT_SYMLINK_NOFOLLOW)
            };
            if r != 0 { Err(io::Error::last_os_error()) } else { Ok(st) }
        }

        /// Creates the unfinished file `name` (exclusively, never through a link, mode 0600), and
        /// opens a second descriptor on the same file for reading. Fails if the name exists.
        #[allow(unsafe_code)]
        pub fn create(&self, name: &str) -> io::Result<(File, File)> {
            let c = cname(name)?;
            let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
            // SAFETY: a valid directory descriptor and a NUL-terminated name; the result is checked.
            let w = unsafe { libc::openat(self.fd.as_raw_fd(), c.as_ptr(), flags, 0o600 as libc::c_uint) };
            if w < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: openat returned a new descriptor that nothing else owns.
            let writer = unsafe { File::from_raw_fd(w) };
            let reader = self.open_read(name)?;
            // The same file: nothing was swapped in between (the folder is ours alone, but the check is cheap).
            let (a, b) = (fstat(writer.as_raw_fd())?, fstat(reader.as_raw_fd())?);
            if (a.st_dev, a.st_ino) != (b.st_dev, b.st_ino) {
                return Err(io::Error::other("the cache file changed while it was created"));
            }
            Ok((writer, reader))
        }

        /// Opens `name` for reading: a regular file owned by this user, never through a link.
        #[allow(unsafe_code)]
        pub fn open_read(&self, name: &str) -> io::Result<File> {
            let c = cname(name)?;
            // O_NONBLOCK: a planted FIFO must not hold the thread (it is refused below).
            let flags = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
            // SAFETY: a valid directory descriptor and a NUL-terminated name; the result is checked.
            let fd = unsafe { libc::openat(self.fd.as_raw_fd(), c.as_ptr(), flags) };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: openat returned a new descriptor that nothing else owns.
            let file = unsafe { File::from_raw_fd(fd) };
            let st = fstat(file.as_raw_fd())?;
            if st.st_mode & libc::S_IFMT != libc::S_IFREG || st.st_uid != euid() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{name}: not a regular file of ours"),
                ));
            }
            Ok(file)
        }

        /// Renames `from` to `to` inside the folder (replacing `to`).
        #[allow(unsafe_code)]
        pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
            let (a, b) = (cname(from)?, cname(to)?);
            let fd = self.fd.as_raw_fd();
            // SAFETY: a valid directory descriptor and two NUL-terminated names.
            if unsafe { libc::renameat(fd, a.as_ptr(), fd, b.as_ptr()) } != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        /// Removes `name`, but only a regular file of ours: anything else is refused, not removed.
        /// (`unlinkat` removes a link itself and never what it points to; the check keeps even that
        /// from happening to a file that is not the cache's.)
        #[allow(unsafe_code)]
        pub fn remove(&self, name: &str) -> io::Result<()> {
            let c = cname(name)?;
            let st = self.stat(name)?;
            if st.st_mode & libc::S_IFMT != libc::S_IFREG || st.st_uid != euid() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{name}: not a regular file of ours: not removed"),
                ));
            }
            // SAFETY: a valid directory descriptor and a NUL-terminated name.
            if unsafe { libc::unlinkat(self.fd.as_raw_fd(), c.as_ptr(), 0) } != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        /// Whether `name` may be replaced by a rename: it is absent, or a regular file of ours. A link,
        /// a folder or anyone else's file in its place is refused (renaming over a link would remove
        /// it): the caller fails and leaves it alone.
        pub fn replaceable(&self, name: &str) -> io::Result<()> {
            match self.stat(name) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e),
                Ok(st) if st.st_mode & libc::S_IFMT == libc::S_IFREG && st.st_uid == euid() => Ok(()),
                Ok(_) => Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{name}: not a regular file of ours: not replaced"),
                )),
            }
        }

        /// Makes the folder's entries durable (after a rename).
        #[allow(unsafe_code)]
        pub fn sync(&self) -> io::Result<()> {
            // SAFETY: fsync on a descriptor we own.
            if unsafe { libc::fsync(self.fd.as_raw_fd()) } != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        /// Bytes available to this user on the folder's file system.
        #[allow(unsafe_code)]
        pub fn free_bytes(&self) -> io::Result<u64> {
            // SAFETY: an all-zero `statvfs` is a valid value for fstatvfs to fill.
            let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
            // SAFETY: a valid descriptor and a statvfs to fill.
            if unsafe { libc::fstatvfs(self.fd.as_raw_fd(), &raw mut s) } != 0 {
                return Err(io::Error::last_os_error());
            }
            // The field types differ by platform (32-bit on some): the conversions are needed there.
            #[allow(clippy::useless_conversion)]
            Ok(u64::from(s.f_bavail).saturating_mul(u64::from(s.f_frsize)))
        }
    }

    #[allow(unsafe_code)]
    fn fstat(fd: i32) -> io::Result<libc::stat> {
        // SAFETY: an all-zero `stat` is a valid value for fstat to fill.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: a valid descriptor and a stat to fill.
        if unsafe { libc::fstat(fd, &raw mut st) } != 0 { Err(io::Error::last_os_error()) } else { Ok(st) }
    }
}

#[cfg(all(windows, feature = "win-cachefs"))]
#[path = "cachefs_windows.rs"]
mod imp;

#[cfg(not(any(unix, all(windows, feature = "win-cachefs"))))]
mod imp {
    use super::*;

    /// The cache folder: not implemented on this platform; the view is refused at mount.
    #[derive(Debug)]
    pub struct CacheDir;

    fn unsupported<T>() -> io::Result<T> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the upsampled view's cache is not available on this platform",
        ))
    }

    impl CacheDir {
        pub fn open(_: &Path, _: bool) -> io::Result<CacheDir> {
            unsupported()
        }
        pub fn list(&self) -> io::Result<(Vec<Found>, Vec<Foreign>)> {
            unsupported()
        }
        pub fn create(&self, _: &str) -> io::Result<(File, File)> {
            unsupported()
        }
        pub fn open_read(&self, _: &str) -> io::Result<File> {
            unsupported()
        }
        pub fn rename(&self, _: &str, _: &str) -> io::Result<()> {
            unsupported()
        }
        pub fn remove(&self, _: &str) -> io::Result<()> {
            unsupported()
        }
        pub fn sync(&self) -> io::Result<()> {
            unsupported()
        }
        pub fn replaceable(&self, _: &str) -> io::Result<()> {
            unsupported()
        }
        pub fn free_bytes(&self) -> io::Result<u64> {
            unsupported()
        }
    }
}

pub use imp::CacheDir;

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    fn private() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        d
    }

    fn key(c: char) -> String {
        c.to_string().repeat(64)
    }

    #[test]
    fn only_hash_names_pass() {
        assert!(
            name(&key('a'), "dsf").is_ok()
                && name(&key('0'), "part").is_ok()
                && name(&key('f'), "sum").is_ok()
        );
        for bad in [
            "",
            "A".repeat(64).as_str(),
            "../etc/passwd",
            &"a".repeat(63),
            &"a".repeat(65),
            "Some Album - 01 - Title",
        ] {
            assert!(name(bad, "dsf").is_err(), "{bad}");
        }
        assert!(name(&key('a'), "txt").is_err() && name(&key('a'), "dsf/x").is_err());
    }

    #[test]
    fn the_root_must_be_ours_alone_and_not_a_link() {
        let d = private();
        let root = d.path().join("c");
        CacheDir::open(&root, true).unwrap();
        assert_eq!(std::fs::metadata(&root).unwrap().permissions().mode() & 0o777, 0o700, "created 0700");
        // Open to others: refused.
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(CacheDir::open(&root, false).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        // A link as the root: not followed.
        let link = d.path().join("link");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        assert!(CacheDir::open(&link, false).is_err());
        // A file is no folder, and nothing is created when not asked.
        assert!(CacheDir::open(&d.path().join("absent"), false).is_err());
        assert!(!d.path().join("absent").exists());
    }

    #[test]
    #[allow(unsafe_code)]
    fn nothing_is_followed_replaced_or_removed_through_a_link_or_a_special_file() {
        let d = private();
        let root = d.path().join("c");
        let dir = CacheDir::open(&root, true).unwrap();
        let victim = d.path().join("victim");
        std::fs::write(&victim, b"precious").unwrap();
        let (a, b, c) =
            (format!("{}.part", key('a')), format!("{}.dsf", key('b')), format!("{}.dsf", key('c')));
        std::os::unix::fs::symlink(&victim, root.join(&a)).unwrap();
        std::os::unix::fs::symlink(&victim, root.join(&b)).unwrap();
        // The exclusive create does not follow, replace or truncate what is there.
        assert_eq!(dir.create(&a).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
        // Reading, removing and replacing a link are refused.
        assert!(dir.open_read(&b).is_err());
        assert_eq!(dir.remove(&b).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(dir.replaceable(&b).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert!(root.join(&b).symlink_metadata().unwrap().file_type().is_symlink());
        // A FIFO: refused at once, the thread is not held.
        let fifo = std::ffi::CString::new(root.join(&c).to_str().unwrap()).unwrap();
        // SAFETY: a NUL-terminated path in a folder of ours.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        let t = std::time::Instant::now();
        assert!(dir.open_read(&c).is_err());
        assert!(t.elapsed() < std::time::Duration::from_secs(1));
        // A folder in a file's place.
        let sub = format!("{}.sum", key('d'));
        std::fs::create_dir(root.join(&sub)).unwrap();
        assert!(dir.open_read(&sub).is_err() && dir.remove(&sub).is_err());
        // The listing calls them foreign, and counts only what is ours.
        let own = format!("{}.dsf", key('e'));
        let (mut w, r) = dir.create(&own).unwrap();
        w.write_all(b"12345").unwrap();
        drop((w, r));
        let (found, foreign) = dir.list().unwrap();
        assert_eq!(
            found.iter().map(|f| (f.key.clone(), f.suffix, f.size)).collect::<Vec<_>>(),
            [(key('e'), "dsf", 5)]
        );
        assert_eq!(foreign.len(), 4, "{foreign:?}");
        assert!(root.join(&sub).is_dir() && victim.exists());
        // Our own file: renamed and removed normally.
        dir.rename(&own, &format!("{}.dsf", key('f'))).unwrap();
        dir.remove(&format!("{}.dsf", key('f'))).unwrap();
    }

    #[test]
    fn every_listing_shows_the_folder_as_it_is_now() {
        let d = private();
        let dir = CacheDir::open(&d.path().join("c"), true).unwrap();
        let (a, b) = (format!("{}.dsf", key('a')), format!("{}.dsf", key('b')));
        drop(dir.create(&a).unwrap());
        assert_eq!(dir.list().unwrap().0.len(), 1, "made after the folder was opened");
        assert_eq!(dir.list().unwrap().0.len(), 1, "listed twice");
        drop(dir.create(&b).unwrap());
        assert_eq!(dir.list().unwrap().0.len(), 2);
        dir.remove(&a).unwrap();
        assert_eq!(dir.list().unwrap().0.len(), 1);
    }

    #[test]
    fn free_space_and_sync_work() {
        let d = private();
        let dir = CacheDir::open(&d.path().join("c"), true).unwrap();
        assert!(dir.free_bytes().unwrap() > 0);
        dir.sync().unwrap();
    }
}

#[cfg(all(test, windows, feature = "win-cachefs"))]
#[allow(clippy::unwrap_used)]
mod win_tests {
    use super::*;
    use std::io::Write;

    fn key(c: char) -> String {
        c.to_string().repeat(64)
    }

    #[test]
    fn make_list_rename_remove() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("cache");
        let c = CacheDir::open(&root, true).unwrap();
        let part = name(&key('a'), PART).unwrap();
        let data = name(&key('a'), DATA).unwrap();
        let (mut w, r) = c.create(&part).unwrap();
        assert!(c.create(&part).is_err(), "exclusive");
        w.write_all(b"hello").unwrap();
        w.flush().unwrap();
        let mut b = [0u8; 5];
        read_exact_at(&r, &mut b, 0).unwrap();
        assert_eq!(&b, b"hello");
        c.replaceable(&data).unwrap();
        c.rename(&part, &data).unwrap(); // with both handles still open
        let (found, foreign) = c.list().unwrap();
        assert!(foreign.is_empty(), "{foreign:?}");
        assert_eq!((found.len(), found[0].size, found[0].suffix), (1, 5, DATA));
        drop((w, r));
        c.remove(&data).unwrap();
        assert!(c.list().unwrap().0.is_empty());
        assert!(c.free_bytes().unwrap() > 0);
        c.sync().unwrap();
        // The same folder opens again (a second handle in this process).
        CacheDir::open(&root, false).unwrap();
    }

    #[test]
    fn foreign_names_and_junctions_are_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("cache");
        let c = CacheDir::open(&root, true).unwrap();
        std::fs::write(root.join("notes.txt"), b"x").unwrap();
        // A junction needs no privilege.
        let victim = d.path().join("victim");
        std::fs::create_dir(&victim).unwrap();
        let link = root.join(name(&key('b'), DATA).unwrap());
        let st = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&victim)
            .output()
            .unwrap();
        assert!(st.status.success(), "{st:?}");
        let (found, foreign) = c.list().unwrap();
        assert!(found.is_empty());
        assert_eq!(foreign.len(), 2, "{foreign:?}");
        assert!(c.open_read(&name(&key('b'), DATA).unwrap()).is_err());
        assert!(c.remove(&name(&key('b'), DATA).unwrap()).is_err());
        assert!(c.replaceable(&name(&key('b'), DATA).unwrap()).is_err());
        assert!(victim.exists() && link.exists(), "nothing was removed");
        assert!(c.create("..").is_err() && c.create(r"a\b").is_err() && c.open_read("x:y").is_err());
    }

    #[test]
    fn a_junction_as_the_folder_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = d.path().join("link");
        let st = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&real)
            .output()
            .unwrap();
        assert!(st.status.success(), "{st:?}");
        assert!(CacheDir::open(&link, false).is_err());
    }
}

/// The retry loops behind `read_exact_at` and `write_all_at`. A real file rarely gives a short or an interrupted
/// call, so the tests play the file.
#[cfg(test)]
mod loop_tests {
    use super::*;

    const DATA: &[u8] = b"0123456789";

    #[test]
    fn a_short_read_goes_on_behind_it_and_an_interrupted_one_is_asked_again() {
        let mut asked = Vec::new();
        let mut buf = [0u8; 6];
        fill(&mut buf, 2, |b, at| {
            asked.push((at, b.len()));
            if asked.len() == 2 {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            let n = b.len().min(2);
            b[..n].copy_from_slice(&DATA[at as usize..at as usize + n]);
            Ok(n)
        })
        .unwrap();
        assert_eq!(&buf, b"234567");
        assert_eq!(asked, [(2, 6), (4, 4), (4, 4), (6, 2)]);
    }

    #[test]
    fn a_read_error_and_the_end_of_the_file_are_returned_at_once() {
        for (answer, want) in [
            (Err(io::ErrorKind::PermissionDenied), io::ErrorKind::PermissionDenied),
            (Ok(0), io::ErrorKind::UnexpectedEof),
        ] {
            let mut calls = 0;
            let got = fill(&mut [0u8; 4], 0, |_, _| {
                calls += 1;
                assert_eq!(calls, 1, "asked again after {want:?}");
                answer.map_err(io::Error::from)
            });
            assert_eq!(got.unwrap_err().kind(), want);
        }
    }

    #[test]
    fn a_short_write_goes_on_behind_it_and_an_interrupted_one_is_tried_again() {
        let (mut file, mut calls) = ([b'.'; 10], 0);
        drain(b"abcdef", 3, |b, at| {
            calls += 1;
            if calls == 2 {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            let n = b.len().min(2);
            file[at as usize..at as usize + n].copy_from_slice(&b[..n]);
            Ok(n)
        })
        .unwrap();
        assert_eq!(&file, b"...abcdef.");
        assert_eq!(calls, 4);
    }

    #[test]
    fn a_write_error_and_a_write_of_nothing_are_returned_at_once() {
        for (answer, want) in
            [(Err(io::ErrorKind::StorageFull), io::ErrorKind::StorageFull), (Ok(0), io::ErrorKind::WriteZero)]
        {
            let mut calls = 0;
            let got = drain(b"abcd", 0, |_, _| {
                calls += 1;
                assert_eq!(calls, 1, "tried again after {want:?}");
                answer.map_err(io::Error::from)
            });
            assert_eq!(got.unwrap_err().kind(), want);
        }
    }
}
