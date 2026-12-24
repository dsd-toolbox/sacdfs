// SPDX-License-Identifier: GPL-3.0-or-later

//! Looks at the files of the images opened so far, one `stat` each, for [`crate::tree::Tree::sweep`]:
//! an image rewritten in place moves no folder's time, so nothing else finds it until someone lists
//! its folder or reads it, which an NFS client that holds names and bytes does not do (#1045).
//!
//! *Why on a thread of its own:* the request for the root's attributes starts a look, and every path
//! goes through the root. An image on a source that hangs would hold up requests for all others
//! (#63). The request waits 100 ms for the result, enough for a local library, and else the next one
//! passes on what was found. One look runs at a time, so a hung source holds one thread; nothing
//! else is found until it answers.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use crate::disc::Disc;
use crate::handles::Stamp;

/// How long the request that starts a look waits for its end.
const WAIT: Duration = Duration::from_millis(100);

/// The next look comes no sooner than this many times what the last one took, so that a large
/// library on a slow share spends about a twentieth of the time on it.
const REST: u32 = 20;

/// The images opened so far and what the looks at them found.
#[derive(Debug, Default)]
pub struct ImageLooks {
    state: Mutex<State>,
    ended: Condvar,
}

#[derive(Debug, Default)]
struct State {
    seen: BTreeMap<PathBuf, Seen>,
    /// Found by a look and not taken yet ([`ImageLooks::look`]).
    found: Vec<Changed>,
    running: bool,
    /// When the next look is due; `None` before the first.
    due: Option<Instant>,
}

/// An image as it was when last opened or looked at.
#[derive(Debug, Clone)]
struct Seen {
    stamp: Stamp,
    /// Its disc while that is held: none for an image that did not open, was let go of (#237) or
    /// was found to hold another disc.
    disc: Weak<Disc>,
}

/// An image file that changed.
#[derive(Debug)]
pub enum Changed {
    /// It holds another disc than this one.
    Disc(Arc<Disc>),
    /// There is no disc to compare it with: a copy that goes on, or an image let go of, whose names
    /// a client may still hold.
    File(PathBuf),
}

impl ImageLooks {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Notes what the image file at `path` is like now, and its disc if it opened.
    pub fn saw(&self, path: &Path, stamp: Stamp, disc: Weak<Disc>) {
        self.state().seen.insert(path.to_owned(), Seen { stamp, disc });
    }

    /// Starts a look if one is due, at most once per `every`, and takes what was found by now.
    pub fn look(self: &Arc<Self>, every: Duration) -> Vec<Changed> {
        let mut st = self.state();
        if !st.running && !st.seen.is_empty() && st.due.is_none_or(|due| Instant::now() >= due) {
            st.running = true;
            drop(st);
            let looks = self.clone();
            let thread = std::thread::Builder::new().name("sacdfs-images".to_owned());
            let started = thread.spawn(move || looks.run(every));
            st = self.state();
            if started.is_ok() {
                let end = self.ended.wait_timeout_while(st, WAIT, |s| s.running);
                st = end.unwrap_or_else(|p| p.into_inner()).0;
            } else {
                // No thread to be had now: tried again when the next look is due.
                st.running = false;
                st.due = Some(Instant::now() + every);
            }
        }
        std::mem::take(&mut st.found)
    }

    /// One look at every image.
    fn run(&self, every: Duration) {
        let _running = Running { looks: self, every, start: Instant::now() };
        let list: Vec<(PathBuf, Seen)> =
            self.state().seen.iter().map(|(p, s)| (p.clone(), s.clone())).collect();
        for (path, was) in list {
            self.look_at(&path, &was);
        }
    }

    /// Looks at one image file, which was like `was` before. Its TOC is read only if it changed.
    fn look_at(&self, path: &Path, was: &Seen) {
        let now = match Stamp::at(path) {
            Ok(now) if now == was.stamp => return,
            Ok(now) => Some(now),
            // Gone: its folder's time moved, and it is noted again when it is back and opened.
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            // Not known now.
            Err(_) => return,
        };
        let (seen, found) = match now {
            None => (None, None),
            Some(now) => match was.disc.upgrade() {
                // The same disc copied over itself. If it could not be read, its stamp is still the
                // old one, and it is looked at again.
                Some(disc) if disc.current() => {
                    (Some(Seen { stamp: disc.stamp(), disc: was.disc.clone() }), None)
                }
                Some(disc) => (Some(Seen { stamp: now, disc: Weak::new() }), Some(Changed::Disc(disc))),
                None => (Some(Seen { stamp: now, disc: Weak::new() }), Some(Changed::File(path.to_owned()))),
            },
        };
        let mut st = self.state();
        st.found.extend(found);
        // Opened again meanwhile: what that noted is newer.
        if st.seen.get(path).is_none_or(|s| s.stamp != was.stamp || !s.disc.ptr_eq(&was.disc)) {
            return;
        }
        match seen {
            Some(seen) => st.seen.insert(path.to_owned(), seen),
            None => st.seen.remove(path),
        };
    }
}

/// A look that runs. Dropped at its end, also by a panic: the next one can start, after a rest.
struct Running<'a> {
    looks: &'a ImageLooks,
    every: Duration,
    start: Instant,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let mut st = self.looks.state();
        st.running = false;
        st.due = Some(Instant::now() + (self.start.elapsed() * REST).max(self.every));
        drop(st);
        self.looks.ended.notify_all();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn a_look_that_panics_does_not_stop_the_later_ones() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disc.iso");
        std::fs::write(&path, b"old").unwrap();
        let looks = Arc::new(ImageLooks::default());
        looks.saw(&path, Stamp::at(&path).unwrap(), Weak::new());
        std::fs::write(&path, b"another").unwrap();

        // A look that panics on its way, as `run` would.
        looks.state().running = true;
        let of = looks.clone();
        let panicked = std::thread::spawn(move || {
            let _running = Running { looks: &of, every: Duration::ZERO, start: Instant::now() };
            panic!("a look that panics, on purpose");
        });
        assert!(panicked.join().is_err());

        // The next one runs and finds the change; asked again, as it may take longer than `WAIT`.
        let start = Instant::now();
        loop {
            let found = looks.look(Duration::ZERO);
            if let [Changed::File(p)] = &found[..] {
                assert_eq!(*p, path);
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "no look ran after the panic");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
