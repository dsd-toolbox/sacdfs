// SPDX-License-Identifier: GPL-3.0-or-later

//! Commands and waits that always end, and the clean-up.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// Why a check has no result of its own.
#[derive(Debug, PartialEq, Eq)]
pub enum Fail {
    /// sacdfs is at fault: exit code 1.
    Sacdfs(String),
    /// Something else failed: exit code 3.
    NotChecked(String),
}

/// How a command ended.
#[derive(Debug)]
pub struct Done {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

/// Why a command has no end to report.
#[derive(Debug, PartialEq, Eq)]
pub enum NoEnd {
    TimedOut,
    NotStarted(String),
}

/// Runs `cmd` for at most `limit`. *Why not wait after the kill:* a process inside a read of a hanging mount does not die.
pub fn run(cmd: &mut Command, limit: Duration) -> Result<Done, NoEnd> {
    let start = Instant::now();
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| NoEnd::NotStarted(format!("{:?}: {e}", cmd.get_program())))?;
    let out = child.stdout.take().map(read_all);
    let err = child.stderr.take().map(read_all);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < limit => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                return Err(NoEnd::TimedOut);
            }
        }
    };
    let text = |r: Option<mpsc::Receiver<Vec<u8>>>| {
        let bytes = r.and_then(|r| r.recv_timeout(Duration::from_secs(10)).ok()).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    Ok(Done { code: status.code(), out: text(out), err: text(err) })
}

fn read_all(mut from: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = from.read_to_end(&mut bytes);
        let _ = tx.send(bytes);
    });
    rx
}

/// Runs a command that has to succeed, and returns what it printed.
pub fn must(program: &str, args: &[&str], limit: Duration) -> Result<String, String> {
    match run(Command::new(program).args(args), limit) {
        Ok(d) if d.code == Some(0) => Ok(d.out),
        Ok(d) => Err(format!("{program} {}: {:?} {}", args.join(" "), d.code, d.err.trim())),
        Err(e) => Err(format!("{program} {}: {e:?}", args.join(" "))),
    }
}

/// The time by which a check has to be done.
#[derive(Clone, Copy, Debug)]
pub struct Deadline(Instant);

impl Deadline {
    pub fn after(limit: Duration) -> Deadline {
        Deadline(Instant::now() + limit)
    }

    pub fn is_over(self) -> bool {
        Instant::now() >= self.0
    }

    /// Asks `done` again and again until it says yes; an error when the time is up.
    pub fn wait(
        self,
        what: &str,
        pause: Duration,
        mut done: impl FnMut() -> Result<bool, String>,
    ) -> Result<(), String> {
        while !done()? {
            if self.is_over() {
                return Err(format!("the time was up: {what}"));
            }
            thread::sleep(pause);
        }
        Ok(())
    }
}

/// What has to go at the end, also when the check is stopped by a signal.
#[derive(Debug, Default)]
struct Left {
    containers: Vec<String>,
    mounts: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

static LEFT: Mutex<Left> = Mutex::new(Left { containers: Vec::new(), mounts: Vec::new(), dirs: Vec::new() });

fn left(change: impl FnOnce(&mut Left)) {
    change(&mut LEFT.lock().unwrap_or_else(PoisonError::into_inner));
}

pub fn remove_container_later(name: &str) {
    left(|l| l.containers.push(name.to_owned()));
}

pub fn unmount_later(at: PathBuf) {
    left(|l| l.mounts.push(at));
}

pub fn remove_dir_later(dir: PathBuf) {
    left(|l| l.dirs.push(dir));
}

/// Containers first (they hold the mount), then the mounts, then the folders, but never one with a mount still in it.
pub fn clean_up() {
    let mut l = Left::default();
    left(|all| l = std::mem::take(all));
    let minute = Duration::from_secs(60);
    for c in &l.containers {
        let _ = must("podman", &["rm", "-f", c], minute);
    }
    for m in &l.mounts {
        let m = m.to_string_lossy();
        if must("fusermount3", &["-u", &m], minute).is_err() {
            let _ = must("fusermount3", &["-u", "-z", &m], minute);
        }
    }
    let table = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    for d in &l.dirs {
        let d = d.to_string_lossy();
        if table.is_empty() || table.lines().any(|line| line.contains(&*d)) {
            eprintln!("left in place, still mounted: {d}");
            continue;
        }
        // The copy of a read-only mount is read-only itself.
        let _ = must("chmod", &["-R", "u+w", &d], minute);
        let _ = std::fs::remove_dir_all(&*d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_that_hangs_is_left_behind() {
        let start = Instant::now();
        let r = run(Command::new("sleep").arg("30"), Duration::from_millis(100));
        assert_eq!(r.unwrap_err(), NoEnd::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn code_and_output_are_kept() {
        let d = run(Command::new("sh").args(["-c", "echo a; echo b >&2; exit 4"]), Duration::from_secs(20))
            .unwrap();
        assert_eq!((d.code, d.out.as_str(), d.err.as_str()), (Some(4), "a\n", "b\n"));
        // Under valgrind, and only there, a program that cannot be started looks started and ends with 127: the child
        // reports the failure through memory it shares with its parent, and valgrind gives it a copy of that.
        let valgrind = std::env::var("LD_PRELOAD").is_ok_and(|v| v.contains("vgpreload"));
        match run(&mut Command::new("/no/such"), Duration::from_secs(20)) {
            Err(NoEnd::NotStarted(_)) => {}
            Ok(d) if valgrind => assert_eq!(d.code, Some(127)),
            other => panic!("{other:?}"),
        }
        assert!(must("/no/such", &[], Duration::from_secs(20)).is_err());
        assert!(must("false", &[], Duration::from_secs(20)).is_err());
    }

    #[test]
    fn a_wait_without_an_end_stops_at_the_deadline() {
        let d = Deadline::after(Duration::from_millis(50));
        let e = d.wait("still scanning", Duration::from_millis(5), || Ok(false)).unwrap_err();
        assert_eq!(e, "the time was up: still scanning");
        assert_eq!(d.wait("", Duration::ZERO, || Ok(true)), Ok(())); // done is done, however late
        assert_eq!(d.wait("", Duration::ZERO, || Err("x".into())), Err("x".into()));
    }
}
