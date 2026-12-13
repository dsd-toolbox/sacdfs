// SPDX-License-Identifier: GPL-3.0-or-later

//! [`super`] on Windows: the cache folder as a directory handle, and every entry opened relative
//! to it with `NtCreateFile` (`RootDirectory` set) and `FILE_OPEN_REPARSE_POINT`, so that nothing
//! is resolved from a path after the root is open and a link (symlink, junction, mount point) is
//! seen as itself and refused. What is not ours (another owner, a folder, a reparse point, another
//! name) is listed as foreign and never removed.
//!
//! The folder must be closed to others, as on Unix: its owner is ours and its access list (which must
//! exist) allows only this process's user and default owner, Owner Rights, SYSTEM and the
//! Administrators group; any other allow entry (Users, Authenticated Users, Everyone, another
//! account) refuses it. A folder sacdfs creates gets the list `D:P(A;OICI;FA;;;OW)`, and each file is
//! created with the explicit private list `D:P(A;;FA;;;OW)` (owner only), not an inherited one.
//!
//! Differences from the Unix code, stated in the user guide: folder entries are not flushed (NTFS
//! makes them durable with the file's own flush); removal and rename use POSIX semantics, so a file
//! that a reader still has open can be removed or replaced; with an elevated token the default owner
//! is the Administrators group, so then any administrator's folder and files count as ours.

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
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation, DACL_SECURITY_INFORMATION, EqualSid, GetAce,
    GetAclInformation, GetLengthSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, SECURITY_ATTRIBUTES,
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
/// Owner Rights (S-1-3-4), SYSTEM (S-1-5-18) and Administrators (S-1-5-32-544): allowed in the folder's
/// access list besides this process's own SIDs.
const OWNER_RIGHTS: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 3, 4, 0, 0, 0];
const SYSTEM_SID: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
const ADMINS_SID: [u8; 16] = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x20, 0x02, 0, 0];
/// The list of each cache file: full access for its owner and nobody else, nothing inherited.
const FILE_SDDL: &str = "D:P(A;;FA;;;OW)";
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

/// The SIDs of the allow entries in the access list of the object open as `h`; `None` for a null list
/// (everyone has access). An allow entry of a kind this code does not read gives an empty SID, which
/// matches nothing and so is refused.
#[allow(unsafe_code)]
fn dacl_allowed(h: HANDLE) -> io::Result<Option<Vec<Vec<u8>>>> {
    let mut acl: *mut ACL = std::ptr::null_mut();
    let mut sd = std::ptr::null_mut();
    // SAFETY: a valid handle with READ_CONTROL; the list points into `sd`, which is freed below.
    let rc = unsafe {
        GetSecurityInfo(
            h,
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut acl,
            std::ptr::null_mut(),
            &raw mut sd,
        )
    };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    let r = (|| {
        if acl.is_null() {
            return Ok(None);
        }
        // SAFETY: an all-zero ACL_SIZE_INFORMATION is valid: it holds integers only.
        let mut size: ACL_SIZE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid list and a structure of the size given.
        if unsafe {
            GetAclInformation(
                acl,
                (&raw mut size).cast(),
                size_of::<ACL_SIZE_INFORMATION>() as u32,
                AclSizeInformation,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut sids = Vec::new();
        for n in 0..size.AceCount {
            let mut ace: *mut core::ffi::c_void = std::ptr::null_mut();
            // SAFETY: an index below the count; the entry points into the list, alive here.
            if unsafe { GetAce(acl, n, &raw mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: a non-null entry starts with an ACE_HEADER; null is None.
            let Some(header) = (unsafe { ace.cast::<ACE_HEADER>().as_ref() }) else {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            };
            let kind = header.AceType;
            match kind {
                // ACCESS_ALLOWED_ACE: header, mask (u32), then the SID.
                0 => {
                    // SAFETY: the SID of this entry is valid and inside the list.
                    let sid = unsafe { ace.cast::<u8>().add(8) };
                    // SAFETY: as above, its length is read from the SID itself.
                    let len = unsafe { GetLengthSid(sid.cast()) } as usize;
                    // SAFETY: `len` bytes of the SID, inside the entry.
                    sids.push(unsafe { std::slice::from_raw_parts(sid, len) }.to_vec());
                }
                // The deny entries (plain, object, callback, callback object) take rights away.
                1 | 6 | 10 | 12 => {}
                // Allow entries of another kind (object, callback): not read, so not accepted.
                _ => sids.push(Vec::new()),
            }
        }
        Ok(Some(sids))
    })();
    // SAFETY: `sd` was allocated by GetSecurityInfo for us to free.
    unsafe { LocalFree(sd) };
    r
}

/// The text form (`S-1-5-...`) of a whole SID.
#[allow(unsafe_code)]
fn sid_text(sid: &[u8]) -> io::Result<String> {
    let mut p: *mut u16 = std::ptr::null_mut();
    // SAFETY: `sid` is a whole SID copied from a token; the result is checked.
    if unsafe { ConvertSidToStringSidW(sid.as_ptr().cast_mut().cast(), &raw mut p) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success `p` is a NUL-terminated string that we free below.
    let text = unsafe {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    };
    // SAFETY: `p` was allocated by the conversion for us to free.
    unsafe { LocalFree(p.cast()) };
    Ok(text)
}

/// `rest` (the SDDL list) with this process's user named as the owner. Without it the owner of a new
/// object is the token's default owner, which in an elevated administrator's token is the group
/// Administrators, and the Owner Rights entry then does not give the user the access it names.
fn owned_sddl(rest: &str) -> io::Result<String> {
    Ok(format!("O:{}{rest}", sid_text(&token_sid(TokenUser)?)?))
}

/// A security descriptor from SDDL text, to be freed with `LocalFree`.
#[allow(unsafe_code)]
fn sd_from(sddl: &str) -> io::Result<*mut core::ffi::c_void> {
    let wide: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
    let mut sd = std::ptr::null_mut();
    // SAFETY: a NUL-terminated string and a place for the descriptor.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide.as_ptr(),
            1,
            &raw mut sd,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(sd)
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
                // files made inside get their own explicit list.
                let sd = sd_from(&owned_sddl("D:P(A;OICI;FA;;;OW)")?)?;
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
        // Closed to others: a list that exists and allows only us (and the system's own accounts).
        let closed = dacl_allowed(root.as_raw_handle())?.is_some_and(|allowed| {
            allowed.iter().all(|a| {
                !a.is_empty()
                    && sids
                        .iter()
                        .map(Vec::as_slice)
                        .chain([&OWNER_RIGHTS[..], &SYSTEM_SID, &ADMINS_SID])
                        .any(|s| a == s)
            })
        });
        if !closed {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "{}: the cache folder must be closed to others (its access list may allow only the user sacdfs runs as, SYSTEM and Administrators)",
                    path.display()
                ),
            ));
        }
        Ok(CacheDir { root, sids })
    }

    /// Opens `name` relative to the folder, as itself (a link is not followed).
    #[allow(unsafe_code)]
    fn nt_open(
        &self,
        name: &str,
        access: u32,
        disposition: u32,
        options: u32,
        private: bool,
    ) -> io::Result<File> {
        let mut wide = cname(name)?;
        let bytes =
            u16::try_from(wide.len() * 2).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let mut us = UNICODE_STRING { Length: bytes, MaximumLength: bytes, Buffer: wide.as_mut_ptr() };
        let sd = if private { sd_from(&owned_sddl(FILE_SDDL)?)? } else { std::ptr::null_mut() };
        let oa = OBJECT_ATTRIBUTES {
            Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: self.root.as_raw_handle(),
            ObjectName: &raw mut us,
            Attributes: OBJ_CASE_INSENSITIVE,
            SecurityDescriptor: sd.cast_const().cast(),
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
        if !sd.is_null() {
            // SAFETY: `sd` was allocated by the conversion for us to free; the call is over.
            unsafe { LocalFree(sd) };
        }
        if st < 0 {
            return Err(nt_err(st));
        }
        // SAFETY: NtCreateFile returned a new handle that nothing else owns.
        Ok(unsafe { File::from_raw_handle(h) })
    }

    /// Opens `name` to be examined (and used with `access`): any kind of entry, never through a link.
    fn probe(&self, name: &str, access: u32) -> io::Result<(File, Info)> {
        let f = self.nt_open(name, access | READ_CONTROL | FILE_READ_ATTRIBUTES, FILE_OPEN, 0, false)?;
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
        // The step is named in the error, with the kind kept.
        let step =
            |what: &'static str| move |e: io::Error| io::Error::new(e.kind(), format!("{name}: {what}: {e}"));
        let writer = self
            .nt_open(
                name,
                FILE_GENERIC_WRITE | READ_CONTROL | FILE_READ_ATTRIBUTES,
                FILE_CREATE,
                FILE_NON_DIRECTORY_FILE,
                true,
            )
            .map_err(step("create"))?;
        let reader = self.open_read(name).map_err(step("open for reading"))?;
        // The same file: nothing was swapped in between (the folder is ours alone, but the check is cheap).
        let (a, b) = (
            info(writer.as_raw_handle(), &self.sids).map_err(step("examine the writer"))?,
            info(reader.as_raw_handle(), &self.sids).map_err(step("examine the reader"))?,
        );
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
        // The Win32 call refuses a root-directory handle (error 87), so the target is the folder's full
        // path and the name; the name has no separator (`cname`), so it stays inside this folder.
        let mut target = final_path(self.root.as_raw_handle())?;
        target.push(u16::from(b'\\'));
        target.extend(cname(to)?);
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
            (&raw mut (*p).RootDirectory).write(std::ptr::null_mut());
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::process::Command;

    fn key(c: char) -> String {
        c.to_string().repeat(64)
    }

    /// A new folder under the temporary folder (the user's own, closed to others).
    fn scratch() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn icacls(path: &Path, args: &[&str]) {
        let st = Command::new("icacls").arg(path).args(args).output().unwrap();
        assert!(st.status.success(), "icacls {args:?}: {}", String::from_utf8_lossy(&st.stdout));
    }

    fn junction(link: &Path, target: &Path) {
        let st =
            Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output().unwrap();
        assert!(st.status.success(), "mklink: {}", String::from_utf8_lossy(&st.stdout));
    }

    #[test]
    fn only_hash_names_pass() {
        assert!(name(&key('a'), "dsf").is_ok() && name(&key('0'), "part").is_ok());
        for bad in ["", "../x", "A".repeat(64).as_str(), "a.dsf:stream"] {
            assert!(name(bad, "dsf").is_err(), "{bad}");
        }
        assert!(name(&key('a'), "dsf:x").is_err() && name(&key('a'), "txt").is_err());
    }

    #[test]
    fn the_root_must_be_ours_closed_and_not_a_link() {
        let d = scratch();
        let root = d.path().join("c");
        CacheDir::open(&root, true).unwrap();
        // Made by open(create): accepted again, and its list is the owner's alone.
        let dir = CacheDir::open(&root, false).unwrap();
        let acl = dacl_allowed(dir.root.as_raw_handle()).unwrap().unwrap();
        assert_eq!(acl, [OWNER_RIGHTS.to_vec()]);
        drop(dir);
        // Open to others: refused, whoever the other is.
        for sid in ["*S-1-1-0", "*S-1-5-11", "*S-1-5-32-545"] {
            icacls(&root, &["/grant", &format!("{sid}:(OI)(CI)R")]);
            assert_eq!(
                CacheDir::open(&root, false).unwrap_err().kind(),
                io::ErrorKind::PermissionDenied,
                "{sid}"
            );
            icacls(&root, &["/remove:g", sid]);
            CacheDir::open(&root, false).unwrap();
        }
        // A junction as the root: not followed.
        let link = d.path().join("link");
        junction(&link, &root);
        assert!(CacheDir::open(&link, false).is_err());
        // Nothing is created when not asked.
        assert!(CacheDir::open(&d.path().join("absent"), false).is_err());
        assert!(!d.path().join("absent").exists());
    }

    #[test]
    fn a_created_file_has_the_owner_alone_in_its_list() {
        let d = scratch();
        let dir = CacheDir::open(&d.path().join("c"), true).unwrap();
        let (w, r) = dir.create(&format!("{}.part", key('a'))).unwrap();
        assert_eq!(dacl_allowed(w.as_raw_handle()).unwrap().unwrap(), [OWNER_RIGHTS.to_vec()]);
        drop((w, r));
    }

    #[test]
    fn nothing_is_followed_replaced_or_removed_through_a_link_or_a_folder() {
        let d = scratch();
        let root = d.path().join("c");
        let dir = CacheDir::open(&root, true).unwrap();
        let victim = d.path().join("victim");
        std::fs::create_dir(&victim).unwrap();
        std::fs::write(victim.join("f"), b"precious").unwrap();
        let (b, c) = (format!("{}.dsf", key('b')), format!("{}.sum", key('d')));
        // A junction in a file's place: not opened, replaced or removed, and its target is untouched.
        junction(&root.join(&b), &victim);
        assert!(dir.open_read(&b).is_err());
        assert_eq!(dir.remove(&b).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(dir.replaceable(&b).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            dir.rename(&b, &format!("{}.dsf", key('9'))).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(dir.create(&b).is_err());
        assert_eq!(std::fs::read(victim.join("f")).unwrap(), b"precious");
        // A folder in a file's place.
        std::fs::create_dir(root.join(&c)).unwrap();
        assert!(dir.open_read(&c).is_err() && dir.remove(&c).is_err());
        // A stream name or a separator never reaches the file system.
        let own = format!("{}.dsf", key('e'));
        for bad in [format!("{own}:s"), format!("..\\{own}"), format!("sub/{own}"), "..".to_owned()] {
            assert!(dir.create(&bad).is_err() && dir.open_read(&bad).is_err(), "{bad}");
        }
        // An existing name is not created again.
        let (mut w, r) = dir.create(&own).unwrap();
        w.write_all(b"12345").unwrap();
        drop((w, r));
        assert_eq!(dir.create(&own).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        // The listing counts only what is ours.
        let (found, foreign) = dir.list().unwrap();
        assert_eq!(
            found.iter().map(|f| (f.key.clone(), f.suffix, f.size)).collect::<Vec<_>>(),
            [(key('e'), "dsf", 5)]
        );
        assert_eq!(foreign.len(), 2, "{foreign:?}");
        assert!(victim.join("f").exists() && root.join(&c).is_dir());
        // Our own file: renamed (replacing) and removed normally.
        let to = format!("{}.dsf", key('f'));
        dir.rename(&own, &to).unwrap();
        assert_eq!(std::fs::read(root.join(&to)).unwrap(), b"12345");
        dir.remove(&to).unwrap();
        assert!(!root.join(&to).exists());
    }

    #[test]
    fn free_space_and_sync_work() {
        let d = scratch();
        let dir = CacheDir::open(&d.path().join("c"), true).unwrap();
        assert!(dir.free_bytes().unwrap() > 0);
        dir.sync().unwrap();
    }
}
