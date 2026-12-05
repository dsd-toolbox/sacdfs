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
//! **Windows: OFF by default (feature `win-cachefs`).** The code below is not enabled until a
//! Windows run of its tests passes and the review points are met: an existing folder's DACL is checked,
//! files are created with an owner-only descriptor, and entries are opened/renamed/removed relative to
//! the held handle (not by path string). Without the feature Windows refuses the view, as before.
//!
//! **Windows (as built; the first design, kept for the record, is this):** the same interface
//! over a directory handle opened once (`CreateFileW` with `FILE_FLAG_BACKUP_SEMANTICS`, then its
//! final path checked and the owner compared with the process's token); entries opened relative to
//! that handle with `NtCreateFile` (`RootDirectory` set) and `FILE_OPEN_REPARSE_POINT`, refusing any
//! file whose attributes carry `FILE_ATTRIBUTE_REPARSE_POINT` (symlinks, junctions, mount points),
//! the unfinished file created with `FILE_CREATE` (`CREATE_NEW`) and a security descriptor
//! granting the user only; rename by `FileRenameInfoEx` with the same root handle; removal by
//! `FILE_DISPOSITION_FLAG_DELETE` on a handle opened with `FILE_OPEN_REPARSE_POINT` (never through a
//! path); `FlushFileBuffers` for durability; free space from `GetDiskFreeSpaceExW` on the root.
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
pub fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    while !buf.is_empty() {
        match read_at(file, buf, offset) {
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
pub fn write_all_at(file: &File, mut buf: &[u8], mut offset: u64) -> io::Result<()> {
    while !buf.is_empty() {
        #[cfg(unix)]
        let r = std::os::unix::fs::FileExt::write_at(file, buf, offset);
        #[cfg(windows)]
        let r = std::os::windows::fs::FileExt::seek_write(file, buf, offset);
        #[cfg(not(any(unix, windows)))]
        let r: io::Result<usize> = Err(io::Error::from(io::ErrorKind::Unsupported));
        match r {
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
            let mut names = Vec::new();
            loop {
                // SAFETY: a valid DIR*; readdir returns null at the end or on an error.
                let ent = unsafe { libc::readdir(dir) };
                if ent.is_null() {
                    break;
                }
                // SAFETY: d_name is a NUL-terminated name inside the entry just returned.
                let n = unsafe { std::ffi::CStr::from_ptr((*ent).d_name.as_ptr()) }.to_bytes().to_vec();
                if n != b"." && n != b".." {
                    names.push(n);
                }
            }
            // SAFETY: closing the stream (and with it the duplicated descriptor).
            unsafe { libc::closedir(dir) };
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
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::PathBuf;
    use windows_sys::Win32::Foundation::{HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
        SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, TOKEN_OWNER,
        TOKEN_QUERY, TokenOwner,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_SHARE_READ,
        GetDiskFreeSpaceExW, GetFileInformationByHandle,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// `READ_CONTROL`: the right to read a file's owner.
    const READ_CONTROL: u32 = 0x0002_0000;
    /// The folder and the files made in it: full control for the owner (the "Owner Rights" alias)
    /// and nobody else, inheritance cut off from the parent (`P`) and passed to what is made inside.
    const SDDL_OWNER_ONLY: &str = "D:P(A;OICI;FA;;;OW)";

    /// The cache folder, open: the handle is held for as long as the cache lives, with no
    /// `FILE_SHARE_DELETE` and no `FILE_SHARE_WRITE`, so nobody can rename, replace or remove the
    /// folder (or one of its parents) under it. Entries are then opened by name below its path with
    /// `FILE_FLAG_OPEN_REPARSE_POINT` (a symlink, junction or mount point is opened itself, never
    /// followed) and the checks are made on the handle that was opened, never on the path.
    #[derive(Debug)]
    pub struct CacheDir {
        root: PathBuf,
        _handle: File,
        /// A `TOKEN_OWNER` of this process with the SID it points to; the owner every file must have.
        /// `u64` words keep the buffer aligned for the structure.
        me: Vec<u64>,
    }

    fn wide(p: &Path) -> io::Result<Vec<u16>> {
        let mut v: Vec<u16> = p.as_os_str().encode_wide().collect();
        if v.contains(&0) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the cache path holds a NUL byte"));
        }
        v.push(0);
        Ok(v)
    }

    fn check_name(name: &str) -> io::Result<()> {
        // The names are checked by `name`; this is the last line against a separator, a stream
        // (`:`), a device name, `..` or NUL.
        let ok = !name.is_empty()
            && name.len() <= 80
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
            && name != "."
            && name != "..";
        if ok { Ok(()) } else { Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file name")) }
    }

    /// The token owner of this process, as a buffer holding a `TOKEN_OWNER`.
    #[allow(unsafe_code)]
    fn token_owner() -> io::Result<Vec<u64>> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: the pseudo handle of this process and a place for the token handle; checked.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: OpenProcessToken returned a new handle that nothing else owns; File closes it.
        let token = unsafe { <File as std::os::windows::io::FromRawHandle>::from_raw_handle(token.cast()) };
        let mut need = 0u32;
        // SAFETY: a size query: no buffer, a place for the size.
        unsafe {
            GetTokenInformation(
                token.as_raw_handle().cast(),
                TokenOwner,
                std::ptr::null_mut(),
                0,
                &raw mut need,
            )
        };
        if need == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u64; (need as usize).div_ceil(8)];
        // SAFETY: a buffer of at least `need` bytes, aligned for TOKEN_OWNER, and a place for the size.
        let ok = unsafe {
            GetTokenInformation(
                token.as_raw_handle().cast(),
                TokenOwner,
                buf.as_mut_ptr().cast(),
                need,
                &raw mut need,
            )
        };
        if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(buf) }
    }

    /// Whether `file` is owned by `me` (the buffer from [`token_owner`]). The handle needs `READ_CONTROL`.
    #[allow(unsafe_code)]
    fn owned_by(file: &File, me: &[u64]) -> io::Result<bool> {
        let mut owner: PSID = std::ptr::null_mut();
        let mut sd = std::ptr::null_mut();
        // SAFETY: a valid handle with READ_CONTROL, places for the owner SID and the descriptor it
        // lives in; the descriptor is freed below.
        let r = unsafe {
            GetSecurityInfo(
                file.as_raw_handle().cast(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &raw mut owner,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut sd,
            )
        };
        if r != 0 {
            return Err(io::Error::from_raw_os_error(r as i32));
        }
        // SAFETY: `me` holds a TOKEN_OWNER written by GetTokenInformation, whose SID points inside it;
        // `owner` points into `sd`, which is alive until the LocalFree below.
        let same =
            unsafe { !owner.is_null() && EqualSid((*me.as_ptr().cast::<TOKEN_OWNER>()).Owner, owner) != 0 };
        // SAFETY: `sd` was allocated by GetSecurityInfo for us to free; it is not used after this.
        unsafe { LocalFree(sd) };
        Ok(same)
    }

    fn is_regular(m: &std::fs::Metadata) -> bool {
        m.file_attributes() & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) == 0
    }

    fn file_id(f: &File) -> io::Result<(u32, u32, u32)> {
        // SAFETY: an all-zero value is valid for the call to fill.
        #[allow(unsafe_code)]
        let mut i: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid handle and a structure to fill.
        #[allow(unsafe_code)]
        let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle().cast(), &raw mut i) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((i.dwVolumeSerialNumber, i.nFileIndexHigh, i.nFileIndexLow))
    }

    impl CacheDir {
        /// Opens (creating, owner-only, if `create`) the folder `path`, and refuses it unless it is a
        /// plain folder (not a link, junction or mount point) owned by this process's user. Unlike
        /// the Unix code the access list of an existing folder is not examined (Windows folders
        /// carry inherited entries for administrators and the system); what is in it is checked file
        /// by file. A folder made here is owner-only.
        #[allow(unsafe_code)]
        pub fn open(path: &Path, create: bool) -> io::Result<CacheDir> {
            let open = || {
                std::fs::OpenOptions::new()
                    .access_mode(FILE_LIST_DIRECTORY | READ_CONTROL)
                    .share_mode(FILE_SHARE_READ)
                    .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                    .open(path)
            };
            let mut r = open();
            if create && r.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
                let w = wide(path)?;
                let sddl: Vec<u16> = SDDL_OWNER_ONLY.encode_utf16().chain([0]).collect();
                let mut sd = std::ptr::null_mut();
                // SAFETY: a NUL-terminated string, a place for the descriptor; freed below.
                let ok = unsafe {
                    ConvertStringSecurityDescriptorToSecurityDescriptorW(
                        sddl.as_ptr(),
                        SDDL_REVISION_1,
                        &raw mut sd,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 {
                    return Err(io::Error::last_os_error());
                }
                let attrs = SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: sd,
                    bInheritHandle: 0,
                };
                // SAFETY: a NUL-terminated path and attributes that live through the call.
                let made = unsafe { CreateDirectoryW(w.as_ptr(), &raw const attrs) };
                let err = io::Error::last_os_error();
                // SAFETY: `sd` was allocated by the conversion for us to free; not used after this.
                unsafe { LocalFree(sd) };
                if made == 0 && err.kind() != io::ErrorKind::AlreadyExists {
                    return Err(err);
                }
                r = open();
            }
            let handle = r?;
            let m = handle.metadata()?;
            if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || !m.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "{}: the cache folder must be a plain folder, not a link or junction",
                        path.display()
                    ),
                ));
            }
            let me = token_owner()?;
            if !owned_by(&handle, &me)? {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{}: the cache folder must be owned by the user sacdfs runs as", path.display()),
                ));
            }
            Ok(CacheDir { root: path.to_owned(), _handle: handle, me })
        }

        /// Opens `name` below the folder without following a link, with `access`, and returns it only
        /// when it is a regular file owned by this user.
        fn open_ours(&self, name: &str, access: u32) -> io::Result<(File, std::fs::Metadata)> {
            check_name(name)?;
            let f = std::fs::OpenOptions::new()
                .access_mode(access | READ_CONTROL)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(self.root.join(name))?;
            let m = f.metadata()?;
            if !is_regular(&m) || !owned_by(&f, &self.me)? {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{name}: not a regular file of ours"),
                ));
            }
            Ok((f, m))
        }

        /// Lists the folder: what the cache made, and what it did not (never touched).
        pub fn list(&self) -> io::Result<(Vec<Found>, Vec<Foreign>)> {
            let (mut found, mut foreign) = (Vec::new(), Vec::new());
            for ent in std::fs::read_dir(&self.root)? {
                let raw = ent?.file_name();
                let shown = raw.to_string_lossy().into_owned();
                let parsed = raw.to_str().and_then(|n| {
                    let (key, suffix) = n.split_once('.')?;
                    let suffix = [DATA, PART, SUM].into_iter().find(|s| *s == suffix)?;
                    is_key(key).then(|| (key.to_owned(), suffix))
                });
                let Some((key, suffix)) = parsed else {
                    foreign.push(Foreign { name: shown, why: "not a cache file name" });
                    continue;
                };
                // Read-attributes access only: listing never needs to read what is there.
                match self.open_ours(&format!("{key}.{suffix}"), 0x0080) {
                    Ok((_, m)) => found.push(Found {
                        key,
                        suffix,
                        size: m.len(),
                        mtime: m.modified().unwrap_or(std::time::UNIX_EPOCH),
                    }),
                    Err(e) if e.kind() == io::ErrorKind::PermissionDenied => foreign.push(Foreign {
                        name: shown,
                        why: "not a regular file of ours (a link, folder or another user's file)",
                    }),
                    Err(_) => foreign.push(Foreign { name: shown, why: "cannot be examined" }),
                }
            }
            Ok((found, foreign))
        }

        /// Creates the unfinished file `name` (exclusively, never through a link; it inherits the
        /// folder's owner-only access list), and opens a second handle on the same file for reading.
        /// Fails if the name exists.
        pub fn create(&self, name: &str) -> io::Result<(File, File)> {
            check_name(name)?;
            let writer = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(self.root.join(name))?;
            let reader = self.open_read(name)?;
            // The same file: nothing was swapped in between (the folder is ours alone, but the check is cheap).
            if file_id(&writer)? != file_id(&reader)? {
                return Err(io::Error::other("the cache file changed while it was created"));
            }
            Ok((writer, reader))
        }

        /// Opens `name` for reading: a regular file owned by this user, never through a link. The
        /// handle allows rename and removal of the file while it is open (the cache does both).
        pub fn open_read(&self, name: &str) -> io::Result<File> {
            // GENERIC_READ.
            Ok(self.open_ours(name, 0x8000_0000)?.0)
        }

        /// Renames `from` to `to` inside the folder (replacing `to`).
        pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
            check_name(from)?;
            check_name(to)?;
            std::fs::rename(self.root.join(from), self.root.join(to))
        }

        /// Removes `name`, but only a regular file of ours: anything else is refused, not removed.
        pub fn remove(&self, name: &str) -> io::Result<()> {
            // The checked handle is closed first (it would block the delete); the file is the cache's
            // own and the folder cannot be swapped, so the window is the one of the Unix code.
            drop(self.open_ours(name, 0x0080).map_err(|e| {
                if e.kind() == io::ErrorKind::PermissionDenied {
                    io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        format!("{name}: not a regular file of ours: not removed"),
                    )
                } else {
                    e
                }
            })?);
            std::fs::remove_file(self.root.join(name))
        }

        /// Whether `name` may be replaced by a rename: it is absent, or a regular file of ours.
        pub fn replaceable(&self, name: &str) -> io::Result<()> {
            match self.open_ours(name, 0x0080) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{name}: not a regular file of ours: not replaced"),
                )),
                Err(e) => Err(e),
                Ok(_) => Ok(()),
            }
        }

        /// Makes the folder's entries durable (after a rename): NTFS writes its own log; there is
        /// nothing to flush for a folder.
        #[allow(clippy::unused_self)]
        pub fn sync(&self) -> io::Result<()> {
            Ok(())
        }

        /// Bytes available to this user on the folder's file system.
        #[allow(unsafe_code)]
        pub fn free_bytes(&self) -> io::Result<u64> {
            let w = wide(&self.root)?;
            let mut free = 0u64;
            // SAFETY: a NUL-terminated path and a place for the one value asked for.
            let ok = unsafe {
                GetDiskFreeSpaceExW(w.as_ptr(), &raw mut free, std::ptr::null_mut(), std::ptr::null_mut())
            };
            if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(free) }
        }
    }
}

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
