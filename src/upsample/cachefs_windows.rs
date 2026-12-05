// SPDX-License-Identifier: GPL-3.0-or-later

//! [`super`] on Windows: the cache folder as a directory handle, and every entry opened relative
//! to it with `NtCreateFile` (`RootDirectory` set) and `FILE_OPEN_REPARSE_POINT`, so that nothing
//! is resolved from a path after the root is open and a link (symlink, junction, mount point) is
//! seen as itself and refused. What is not ours (another owner, a folder, a reparse point, another
//! name) is listed as foreign and never removed.
//!
//! Differences from the Unix code, stated in the user guide: the folder's access list is set (owner
//! only, inherited by its files) when sacdfs creates the folder, and for a folder that exists only
//! its type and owner are checked, not its access list; folder entries are not flushed (NTFS makes
//! them durable with the file's own flush); removal and rename use POSIX semantics, so a file that a
//! reader still has open can be removed or replaced.

use super::*;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_CREATE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT,
    NtCreateFile,
};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree, RtlNtStatusToDosError, UNICODE_STRING};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    EqualSid, GetLengthSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, SECURITY_ATTRIBUTES,
    TOKEN_OWNER, TOKEN_QUERY, TOKEN_USER, TokenOwner, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_RENAME_INFO, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfoEx, FileRenameInfoEx, GetDiskFreeSpaceExW,
    GetFileInformationByHandle, GetFinalPathNameByHandleW, SetFileInformationByHandle, VOLUME_NAME_DOS,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

const SYNCHRONIZE: u32 = 0x0010_0000;
const READ_CONTROL: u32 = 0x0002_0000;
const DELETE: u32 = 0x0001_0000;
const FILE_LIST_DIRECTORY: u32 = 0x1;
const FILE_READ_ATTRIBUTES: u32 = 0x80;
const FILE_GENERIC_READ: u32 = 0x0012_0089;
const FILE_GENERIC_WRITE: u32 = 0x0012_0116;
const OBJ_CASE_INSENSITIVE: u32 = 0x40;
const SHARE_ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
/// `FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS`, and
/// `FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS`.
const REPLACE_POSIX: u32 = 0x3;
const DELETE_POSIX: u32 = 0x3;
/// Ticks (100 ns) from 1601 to 1970.
const EPOCH_DIFF: u64 = 116_444_736_000_000_000;

/// The cache folder, open.
#[derive(Debug)]
pub struct CacheDir {
    root: File,
    /// The user and the default owner of this process's token: either owns what is ours.
    sids: Vec<Vec<u8>>,
}

struct Info {
    attrs: u32,
    size: u64,
    mtime: SystemTime,
    id: (u32, u64),
    ours: bool,
}

impl Info {
    fn regular(&self) -> bool {
        self.attrs & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) == 0
    }
}

#[allow(unsafe_code)]
fn nt_err(status: i32) -> io::Error {
    // SAFETY: a pure conversion of a status code.
    let dos = unsafe { RtlNtStatusToDosError(status) };
    io::Error::from_raw_os_error(dos as i32)
}

fn cname(name: &str) -> io::Result<Vec<u16>> {
    // The names are checked by `name`; this is the last line against a separator, a stream, `..` or NUL.
    if name.is_empty() || name.contains(['/', '\\', ':', '\0']) || name == "." || name == ".." {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file name"));
    }
    Ok(name.encode_utf16().collect())
}

#[allow(unsafe_code)]
fn token_sid(class: i32) -> io::Result<Vec<u8>> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo handle of this process and a place for the token; the result is checked.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let r = (|| {
        let mut need = 0u32;
        // SAFETY: the size query: a null buffer of length 0 is allowed and fills `need`.
        unsafe { GetTokenInformation(token, class, std::ptr::null_mut(), 0, &raw mut need) };
        if need == 0 {
            return Err(io::Error::last_os_error());
        }
        // 8-byte aligned storage for TOKEN_USER / TOKEN_OWNER.
        let mut buf = vec![0u64; (need as usize).div_ceil(8)];
        // SAFETY: `buf` holds at least `need` bytes.
        if unsafe { GetTokenInformation(token, class, buf.as_mut_ptr().cast(), need, &raw mut need) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let sid = if class == TokenUser {
            // SAFETY: the call filled a TOKEN_USER at the start of the aligned buffer.
            unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid }
        } else {
            // SAFETY: the call filled a TOKEN_OWNER at the start of the aligned buffer.
            unsafe { (*buf.as_ptr().cast::<TOKEN_OWNER>()).Owner }
        };
        // SAFETY: `sid` points to a valid SID inside `buf`, which is alive here.
        let len = unsafe { GetLengthSid(sid) } as usize;
        // SAFETY: the SID is `len` bytes long, inside `buf`.
        Ok(unsafe { std::slice::from_raw_parts(sid.cast::<u8>(), len) }.to_vec())
    })();
    // SAFETY: the token handle was opened above.
    unsafe { CloseHandle(token) };
    r
}

/// Whether the owner of the object open as `h` is one of `sids`.
#[allow(unsafe_code)]
fn owned_by(h: HANDLE, sids: &[Vec<u8>]) -> io::Result<bool> {
    let mut owner = std::ptr::null_mut();
    let mut sd = std::ptr::null_mut();
    // SAFETY: a valid handle with READ_CONTROL; the owner points into `sd`, which is freed below.
    let rc = unsafe {
        GetSecurityInfo(
            h,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &raw mut owner,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut sd,
        )
    };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    // SAFETY: `owner` is a valid SID inside `sd`; every entry of `sids` is a whole SID copied from a token.
    let ours = !owner.is_null()
        && sids.iter().any(|s| unsafe { EqualSid(owner, s.as_ptr().cast_mut().cast()) } != 0);
    // SAFETY: `sd` was allocated by GetSecurityInfo for us to free.
    unsafe { LocalFree(sd) };
    Ok(ours)
}

#[allow(unsafe_code)]
fn info(h: HANDLE, sids: &[Vec<u8>]) -> io::Result<Info> {
    // SAFETY: an all-zero BY_HANDLE_FILE_INFORMATION is valid: it holds integers only.
    let mut i: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid handle and a structure to fill.
    if unsafe { GetFileInformationByHandle(h, &raw mut i) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let ticks =
        (u64::from(i.ftLastWriteTime.dwHighDateTime) << 32) | u64::from(i.ftLastWriteTime.dwLowDateTime);
    Ok(Info {
        attrs: i.dwFileAttributes,
        size: (u64::from(i.nFileSizeHigh) << 32) | u64::from(i.nFileSizeLow),
        mtime: UNIX_EPOCH + Duration::from_nanos(ticks.saturating_sub(EPOCH_DIFF).saturating_mul(100)),
        id: (i.dwVolumeSerialNumber, (u64::from(i.nFileIndexHigh) << 32) | u64::from(i.nFileIndexLow)),
        ours: owned_by(h, sids)?,
    })
}

#[allow(unsafe_code)]
fn final_path(h: HANDLE) -> io::Result<Vec<u16>> {
    let mut buf = vec![0u16; 1024];
    loop {
        // SAFETY: a valid handle and a buffer of the length given.
        let n = unsafe { GetFinalPathNameByHandleW(h, buf.as_mut_ptr(), buf.len() as u32, VOLUME_NAME_DOS) }
            as usize;
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        if n < buf.len() {
            buf.truncate(n);
            return Ok(buf);
        }
        buf.resize(n + 1, 0);
    }
}

fn not_ours(name: &str, what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, format!("{name}: not a regular file of ours: {what}"))
}

impl CacheDir {
    /// Opens (creating, with access for its owner only, if `create`) the folder `path`, and refuses it
    /// unless it is a directory, not a link, owned by this process's user. The caller canonicalizes the
    /// configured path first.
    #[allow(unsafe_code)]
    pub fn open(path: &Path, create: bool) -> io::Result<CacheDir> {
        let open = || {
            std::fs::OpenOptions::new()
                .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | READ_CONTROL | SYNCHRONIZE)
                .share_mode(SHARE_ALL)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(path)
        };
        let root = match open() {
            Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
                let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
                // Protected list: full access for the owner (OW, "owner rights") and nobody else; the
                // files made inside inherit it (OI, CI).
                let sddl: Vec<u16> = "D:P(A;OICI;FA;;;OW)".encode_utf16().chain([0]).collect();
                let mut sd = std::ptr::null_mut();
                // SAFETY: a NUL-terminated string and a place for the descriptor, freed below.
                if unsafe {
                    ConvertStringSecurityDescriptorToSecurityDescriptorW(
                        sddl.as_ptr(),
                        1,
                        &raw mut sd,
                        std::ptr::null_mut(),
                    )
                } == 0
                {
                    return Err(io::Error::last_os_error());
                }
                let sa = SECURITY_ATTRIBUTES {
                    nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: sd,
                    bInheritHandle: 0,
                };
                // SAFETY: a NUL-terminated path and valid attributes; the result is checked.
                let made = unsafe { CreateDirectoryW(wide.as_ptr(), &raw const sa) };
                let err = io::Error::last_os_error();
                // SAFETY: `sd` was allocated by the conversion for us to free.
                unsafe { LocalFree(sd) };
                if made == 0 && err.kind() != io::ErrorKind::AlreadyExists {
                    return Err(err);
                }
                open()?
            }
            other => other?,
        };
        let sids = vec![token_sid(TokenUser)?, token_sid(TokenOwner)?];
        let i = info(root.as_raw_handle(), &sids)?;
        if i.attrs & FILE_ATTRIBUTE_DIRECTORY == 0 || i.attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 || !i.ours {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "{}: the cache folder must be a folder (not a link) owned by the user sacdfs runs as",
                    path.display()
                ),
            ));
        }
        Ok(CacheDir { root, sids })
    }

    /// Opens `name` relative to the folder, as itself (a link is not followed).
    #[allow(unsafe_code)]
    fn nt_open(&self, name: &str, access: u32, disposition: u32, options: u32) -> io::Result<File> {
        let mut wide = cname(name)?;
        let bytes =
            u16::try_from(wide.len() * 2).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let mut us = UNICODE_STRING { Length: bytes, MaximumLength: bytes, Buffer: wide.as_mut_ptr() };
        let oa = OBJECT_ATTRIBUTES {
            Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: self.root.as_raw_handle(),
            ObjectName: &raw mut us,
            Attributes: OBJ_CASE_INSENSITIVE,
            SecurityDescriptor: std::ptr::null_mut(),
            SecurityQualityOfService: std::ptr::null_mut(),
        };
        let mut h: HANDLE = std::ptr::null_mut();
        // SAFETY: an all-zero IO_STATUS_BLOCK is valid: it holds integers and a pointer.
        let mut iosb: IO_STATUS_BLOCK = unsafe { std::mem::zeroed() };
        // SAFETY: valid pointers to values that outlive the call (`wide` is behind `us`); the status is checked.
        let st = unsafe {
            NtCreateFile(
                &raw mut h,
                access | SYNCHRONIZE,
                &raw const oa,
                &raw mut iosb,
                std::ptr::null(),
                0x80, // FILE_ATTRIBUTE_NORMAL
                SHARE_ALL,
                disposition,
                options | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
                std::ptr::null(),
                0,
            )
        };
        if st < 0 {
            return Err(nt_err(st));
        }
        // SAFETY: NtCreateFile returned a new handle that nothing else owns.
        Ok(unsafe { File::from_raw_handle(h) })
    }

    /// Opens `name` to be examined (and used with `access`): any kind of entry, never through a link.
    fn probe(&self, name: &str, access: u32) -> io::Result<(File, Info)> {
        let f = self.nt_open(name, access | READ_CONTROL | FILE_READ_ATTRIBUTES, FILE_OPEN, 0)?;
        let i = info(f.as_raw_handle(), &self.sids)?;
        Ok((f, i))
    }

    /// Lists the folder: what the cache made, and what it did not (never touched).
    pub fn list(&self) -> io::Result<(Vec<Found>, Vec<Foreign>)> {
        let p = final_path(self.root.as_raw_handle())?;
        let dir = std::path::PathBuf::from(
            <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&p),
        );
        let (mut found, mut foreign) = (Vec::new(), Vec::new());
        for ent in std::fs::read_dir(dir)? {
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
            match self.probe(&format!("{key}.{suffix}"), 0) {
                Ok((_, i)) if !i.regular() => foreign.push(Foreign {
                    name: shown,
                    why: "not a regular file (a link, folder or special file)",
                }),
                Ok((_, i)) if !i.ours => foreign.push(Foreign { name: shown, why: "owned by another user" }),
                Ok((_, i)) => found.push(Found { key, suffix, size: i.size, mtime: i.mtime }),
                Err(_) => foreign.push(Foreign { name: shown, why: "cannot be examined" }),
            }
        }
        Ok((found, foreign))
    }

    /// Creates the unfinished file `name` (exclusively, never through a link), and opens a second
    /// handle on the same file for reading. Fails if the name exists.
    pub fn create(&self, name: &str) -> io::Result<(File, File)> {
        let writer = self.nt_open(name, FILE_GENERIC_WRITE, FILE_CREATE, FILE_NON_DIRECTORY_FILE)?;
        let reader = self.open_read(name)?;
        // The same file: nothing was swapped in between (the folder is ours alone, but the check is cheap).
        let (a, b) = (info(writer.as_raw_handle(), &self.sids)?, info(reader.as_raw_handle(), &self.sids)?);
        if a.id != b.id {
            return Err(io::Error::other("the cache file changed while it was created"));
        }
        Ok((writer, reader))
    }

    /// Opens `name` for reading: a regular file owned by this user, never through a link.
    pub fn open_read(&self, name: &str) -> io::Result<File> {
        let (f, i) = self.probe(name, FILE_GENERIC_READ)?;
        if !i.regular() || !i.ours {
            return Err(not_ours(name, "refused"));
        }
        Ok(f)
    }

    /// Renames `from` to `to` inside the folder (replacing `to`).
    #[allow(unsafe_code)]
    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let target = cname(to)?;
        let (f, i) = self.probe(from, DELETE)?;
        if !i.regular() || !i.ours {
            return Err(not_ours(from, "not renamed"));
        }
        let name_bytes = target.len() * 2;
        let total = size_of::<FILE_RENAME_INFO>() + name_bytes;
        // Aligned storage for the structure followed by the name.
        let mut buf = vec![0u64; total.div_ceil(8)];
        let p = buf.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        // SAFETY: `buf` is aligned and large enough for the structure and `name_bytes` after its
        // first name unit; only fields are written, through raw pointers.
        unsafe {
            (&raw mut (*p).Anonymous).cast::<u32>().write(REPLACE_POSIX);
            (&raw mut (*p).RootDirectory).write(self.root.as_raw_handle());
            (&raw mut (*p).FileNameLength).write(name_bytes as u32);
            std::ptr::copy_nonoverlapping(
                target.as_ptr(),
                (&raw mut (*p).FileName).cast::<u16>(),
                target.len(),
            );
        }
        // SAFETY: a valid handle opened with DELETE, and a buffer of `total` bytes built above.
        let ok = unsafe {
            SetFileInformationByHandle(f.as_raw_handle(), FileRenameInfoEx, buf.as_ptr().cast(), total as u32)
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Removes `name`, but only a regular file of ours: anything else is refused, not removed.
    #[allow(unsafe_code)]
    pub fn remove(&self, name: &str) -> io::Result<()> {
        let (f, i) = self.probe(name, DELETE)?;
        if !i.regular() || !i.ours {
            return Err(not_ours(name, "not removed"));
        }
        let flags: u32 = DELETE_POSIX;
        // SAFETY: a valid handle opened with DELETE and a FILE_DISPOSITION_INFO_EX (one u32).
        let ok = unsafe {
            SetFileInformationByHandle(f.as_raw_handle(), FileDispositionInfoEx, (&raw const flags).cast(), 4)
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Whether `name` may be replaced by a rename: it is absent, or a regular file of ours.
    pub fn replaceable(&self, name: &str) -> io::Result<()> {
        match self.probe(name, 0) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
            Ok((_, i)) if i.regular() && i.ours => Ok(()),
            Ok(_) => Err(not_ours(name, "not replaced")),
        }
    }

    /// Nothing to do: NTFS makes a rename durable with the log, and the files are flushed by the cache.
    #[allow(clippy::unused_self)]
    pub fn sync(&self) -> io::Result<()> {
        Ok(())
    }

    /// Bytes available to this user on the folder's file system.
    #[allow(unsafe_code)]
    pub fn free_bytes(&self) -> io::Result<u64> {
        let mut p = final_path(self.root.as_raw_handle())?;
        p.push(0);
        let mut avail = 0u64;
        // SAFETY: a NUL-terminated path and a place for the answer; the other two are optional.
        let ok = unsafe {
            GetDiskFreeSpaceExW(p.as_ptr(), &raw mut avail, std::ptr::null_mut(), std::ptr::null_mut())
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(avail)
    }
}
