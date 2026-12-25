// SPDX-License-Identifier: GPL-3.0-or-later

//! The sacdfs mount: starting it, asking whether it still answers, and reading its files' tags. Everything that touches the
//! mount runs in a child process (this program again), which may hang without taking the check with it.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::PoisonError;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nix::fcntl::{PosixFadviseAdvice, posix_fadvise};

use crate::check::Job;
use crate::run::{Fail, NoEnd, must, run, unmount_later};
use crate::tags::Files;

/// Mounts the job's images at `at`; the log of sacdfs goes to the file `log` of the results.
pub fn start(job: &Job, options: &[&str], at: &Path, log: &str) -> Result<(), Fail> {
    let (sacdfs, log) = (&job.sacdfs, &job.out.join(log));
    let here = |e: String| Fail::NotChecked(format!("this machine cannot mount: {e}"));
    must("fusermount3", &["--version"], Duration::from_secs(60)).map_err(here)?;
    if !Path::new("/dev/fuse").exists() {
        return Err(here("no /dev/fuse".into()));
    }
    let err = File::create(log).map_err(|e| Fail::NotChecked(format!("{}: {e}", log.display())))?;
    unmount_later(at.to_owned());
    // Not through `run`: the daemon would keep a pipe open.
    let mut child = Command::new(sacdfs)
        .args(["--index-cache", "off"])
        .args(options)
        .args([&job.images, at])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(err)
        .spawn()
        .map_err(|e| Fail::NotChecked(format!("{}: {e}", sacdfs.display())))?;
    let begin = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(None) if begin.elapsed() < Duration::from_secs(300) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            Ok(status) => break status,
            Err(_) => break None,
        }
    };
    if !ended.is_some_and(|s| s.success()) {
        let _ = child.kill();
        let log = std::fs::read(log).unwrap_or_default();
        let log = String::from_utf8_lossy(&log[log.len().saturating_sub(600)..]).into_owned();
        let how = ended.map_or("no answer".into(), |s| s.to_string());
        return Err(Fail::Sacdfs(format!("the mount did not start: {how} {log}")));
    }
    job.mounted.lock().unwrap_or_else(PoisonError::into_inner).push(at.to_owned());
    Ok(())
}

/// This program again, as the child that touches the mount.
fn myself(command: &str, mount: &Path) -> Result<Command, NoEnd> {
    let me: PathBuf = std::env::current_exe().map_err(|e| NoEnd::NotStarted(e.to_string()))?;
    let mut c = Command::new(me);
    c.arg(command).arg(mount);
    Ok(c)
}

/// The tags of every DSF file, read through the mount.
pub fn tags(mount: &Path) -> Result<Files, Fail> {
    let failed = |why: String| Fail::Sacdfs(format!("the files of the mount cannot be read: {why}"));
    match myself("tags", mount).and_then(|mut c| run(&mut c, Duration::from_secs(900))) {
        Ok(d) if d.code == Some(0) => {
            let files: Files = serde_json::from_str(&d.out).map_err(|e| Fail::NotChecked(e.to_string()))?;
            if files.is_empty() { Err(Fail::Sacdfs("the mount shows no file".into())) } else { Ok(files) }
        }
        Ok(d) => Err(failed(d.err)),
        Err(NoEnd::TimedOut) => Err(failed("no answer".into())),
        Err(NoEnd::NotStarted(e)) => Err(Fail::NotChecked(e)),
    }
}

/// Whether the mount still answers.
pub fn answers(mount: &Path) -> bool {
    let r = myself("probe", mount).and_then(|mut c| run(&mut c, Duration::from_secs(60)));
    matches!(r, Ok(d) if d.code == Some(0))
}

/// Whose fault it is that a check could not be made: sacdfs's when the mount no longer answers.
pub fn blame(mount: &Path, why: String) -> Fail {
    if answers(mount) {
        Fail::NotChecked(format!("{why}; the mount answers"))
    } else {
        Fail::Sacdfs(format!("the mount no longer answers ({why})"))
    }
}

/// The child of [`answers`]. The kernel answers for a hanging mount what it has cached, so this asks for a name that nobody
/// has asked for, and reads a file that it first puts out of the cache.
pub fn probe(mount: &Path) -> Result<(), String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    match std::fs::symlink_metadata(mount.join(format!("ask-{}-{now}", std::process::id()))) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        other => return Err(format!("an unknown name: {other:?}")),
    }
    let mut f = first_file(mount)?.ok_or("no file")?;
    posix_fadvise(&f, 0, 0, PosixFadviseAdvice::POSIX_FADV_DONTNEED).map_err(|e| e.to_string())?;
    let mut buf = vec![0; 1 << 20];
    while f.read(&mut buf).map_err(|e| e.to_string())? > 0 {}
    Ok(())
}

fn first_file(dir: &Path) -> Result<Option<File>, String> {
    let text = |e: std::io::Error| e.to_string();
    for e in std::fs::read_dir(dir).map_err(text)? {
        let e = e.map_err(text)?;
        if e.file_type().map_err(text)?.is_dir() {
            if let Some(f) = first_file(&e.path())? {
                return Ok(Some(f));
            }
        } else if e.path().extension().is_some_and(|x| x == "dsf") {
            return File::open(e.path()).map(Some).map_err(text);
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_answers_and_an_empty_one_is_a_mount_that_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        assert!(probe(dir.path()).is_err());
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        std::fs::write(dir.path().join("a/b/x.dsf"), b"x").unwrap();
        assert_eq!(probe(dir.path()), Ok(()));
        assert!(probe(&dir.path().join("a/b/x.dsf")).is_err()); // any other error than "no such file"
    }
}
