// SPDX-License-Identifier: GPL-3.0-or-later

//! Discs shown without an area whose table of contents a lasting read error hides (#1104), and the
//! looks at them later: when every area can be read again, the whole disc takes the place of the
//! incomplete one.
//!
//! *Why on a thread of its own, and one for all discs:* an open on a failing drive or a share that is
//! away can take seconds or hang. No request waits for a look: the request that finds one due starts
//! it, and a later one passes on what it found. One look runs at a time, so many discs that fail
//! together cost one thread, and none of their waits add up in a listing.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use crate::disc::Disc;
use crate::tree::{EIO_TRIES, retry_after};

/// After a look, the next one comes no sooner than this many times what it took, up to
/// [`REST_MAX`], so that a failing drive is not read all the time.
const REST: u32 = 20;

/// The longest rest between two looks.
const REST_MAX: Duration = Duration::from_secs(600);

/// The incomplete discs shown now, and what the looks at them found.
#[derive(Debug, Default)]
pub struct Incomplete {
    state: Mutex<State>,
    /// Whether there is anything to look at or to pass on: all that a request costs without one.
    any: AtomicBool,
}

#[derive(Debug, Default)]
struct State {
    waiting: HashMap<PathBuf, Waiting>,
    /// Discs that can be read whole now, or that were replaced, not taken yet ([`Incomplete::look`]).
    found: Vec<Arc<Disc>>,
    running: bool,
    rest_until: Option<Instant>,
}

/// A disc that is looked at again.
#[derive(Debug)]
struct Waiting {
    disc: Weak<Disc>,
    due: Instant,
    /// Opens that lost the area so far: the waits go on from those before the disc was shown.
    n: u32,
}

impl Incomplete {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn update_any(&self, st: &State) {
        self.any.store(!st.waiting.is_empty() || !st.found.is_empty(), Ordering::Relaxed);
    }

    /// Notes `disc`, now shown without an area: it is looked at again later. One opened again (let go
    /// of for memory in between) keeps its wait.
    pub fn note(&self, disc: &Arc<Disc>) {
        let mut st = self.state();
        let weak = Arc::downgrade(disc);
        st.waiting.entry(disc.path.clone()).and_modify(|w| w.disc = weak.clone()).or_insert_with(|| {
            Waiting { disc: weak, due: Instant::now() + retry_after(EIO_TRIES), n: EIO_TRIES }
        });
        self.update_any(&st);
    }

    /// Drops what is kept for the images whose paths are `gone`, so that it goes with them (#1127). A look
    /// that runs drops what it finds for them.
    pub fn forget(&self, gone: impl Fn(&Path) -> bool) {
        if !self.any.load(Ordering::Relaxed) {
            return;
        }
        // The paths are looked at with no lock held: on a share that is away that takes long.
        let paths: Vec<PathBuf> = {
            let st = self.state();
            st.waiting.keys().cloned().chain(st.found.iter().map(|d| d.path.clone())).collect()
        };
        let went: HashSet<PathBuf> = paths.into_iter().filter(|p| gone(p)).collect();
        if went.is_empty() {
            return;
        }
        let mut st = self.state();
        st.waiting.retain(|p, _| !went.contains(p));
        // Dropped outside the lock: a disc closes its file.
        let (dropped, found) =
            std::mem::take(&mut st.found).into_iter().partition(|d| went.contains(&d.path));
        st.found = found;
        self.update_any(&st);
        drop(st);
        let _: Vec<Arc<Disc>> = dropped;
        went.iter().for_each(|p| crate::disc::forget_incomplete(p));
    }

    /// Whether anything is kept for the image at `path`.
    #[cfg(test)]
    pub(crate) fn keeps(&self, path: &Path) -> bool {
        let st = self.state();
        st.waiting.contains_key(path) || st.found.iter().any(|d| d.path == path)
    }

    /// Starts a look if one is due, waiting for nothing, and takes what earlier ones found: discs
    /// whose folders are to be listed again.
    pub fn look(self: &Arc<Self>) -> Vec<Arc<Disc>> {
        if !self.any.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let mut st = self.state();
        let now = Instant::now();
        let rested = st.rest_until.is_none_or(|t| now >= t);
        if !st.running && rested && st.waiting.values().any(|w| now >= w.due) {
            st.running = true;
            let looks = self.clone();
            let thread = std::thread::Builder::new().name("sacdfs-areas".to_owned());
            if thread.spawn(move || looks.run()).is_err() {
                // No thread to be had now: tried again a little later.
                st.running = false;
                st.rest_until = Some(now + retry_after(1));
            }
        }
        let found = std::mem::take(&mut st.found);
        self.update_any(&st);
        found
    }

    /// One look at every disc that is due, one after the other, with no lock held meanwhile.
    fn run(&self) {
        let _running = Running { looks: self, start: Instant::now() };
        let now = Instant::now();
        let due: Vec<(PathBuf, Weak<Disc>)> = self
            .state()
            .waiting
            .iter()
            .filter(|(_, w)| now >= w.due)
            .map(|(p, w)| (p.clone(), w.disc.clone()))
            .collect();
        for (path, was) in due {
            let disc = was.upgrade();
            let settled = disc.as_ref().is_none_or(|d| d.look_again() || d.is_replaced());
            let mut st = self.state();
            // Opened again meanwhile: that disc is looked at the next time.
            let Some(w) = st.waiting.get_mut(&path).filter(|w| w.disc.ptr_eq(&was)) else { continue };
            if settled {
                st.waiting.remove(&path);
                st.found.extend(disc);
            } else {
                w.n = w.n.saturating_add(1);
                w.due = Instant::now() + retry_after(w.n);
            }
            self.update_any(&st);
        }
    }
}

/// A look that runs. Dropped at its end, also by a panic: the next one can start, after a rest.
struct Running<'a> {
    looks: &'a Incomplete,
    start: Instant,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let mut st = self.looks.state();
        st.running = false;
        st.rest_until = Some(Instant::now() + (self.start.elapsed() * REST).min(REST_MAX));
    }
}
