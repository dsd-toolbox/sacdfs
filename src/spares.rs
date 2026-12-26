// SPDX-License-Identifier: GPL-3.0-or-later

//! Things made for one job at a time and kept for the next: the engine's DST decoders and PCM
//! converters.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// A spare not used for this long is dropped ([`Spares::give`]). *Why 10 s:* as the request
/// threads' own limit; making a converter again costs little if it happens at most this often.
const IDLE: Duration = Duration::from_secs(10);

/// Spares of one kind: a job takes one and gives it back, so there are as many as jobs ran at
/// once in the last [`IDLE`].
///
/// *Why they are dropped (#1127):* they were kept until no one had read anything for a minute.
/// A mount that is always read never got there, and kept as many as had ever run at once: each
/// new peak added some for good, over hours. A converter holds about 1.4 MB for stereo and
/// 2.3 MB for six channels, a decoder about 0.5 MB, and there can be one per thread.
#[derive(Debug)]
pub(crate) struct Spares<T> {
    /// By the time they were given back, the longest unused first.
    list: Mutex<Vec<(Instant, T)>>,
}

impl<T> Spares<T> {
    pub(crate) const fn new() -> Self {
        Spares { list: Mutex::new(Vec::new()) }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(Instant, T)>> {
        self.list.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The spare used last of those that `fits` accepts. *Why the last:* the others go unused, and
    /// can be dropped.
    pub(crate) fn take(&self, fits: impl Fn(&T) -> bool) -> Option<T> {
        let mut list = self.lock();
        let i = list.iter().rposition(|(_, t)| fits(t))?;
        Some(list.remove(i).1)
    }

    /// Keeps `spare` for the next job, and drops those not used for [`IDLE`].
    pub(crate) fn give(&self, spare: T) {
        let old: Vec<_> = {
            let mut list = self.lock();
            // Under the lock, so that the list stays in order.
            let now = Instant::now();
            list.push((now, spare));
            let n = list.partition_point(|(at, _)| now.saturating_duration_since(*at) >= IDLE);
            list.drain(..n).collect()
        };
        drop(old); // not under the lock
    }

    /// Drops the spares that `which` accepts.
    pub(crate) fn drop_all(&self, which: impl Fn(&T) -> bool) {
        let gone: Vec<_> = {
            let mut list = self.lock();
            let (gone, rest) = std::mem::take(&mut *list).into_iter().partition(|(_, t)| which(t));
            *list = rest;
            gone
        };
        drop(gone); // not under the lock
    }

    /// Makes the spares that `which` accepts look unused for `by` longer.
    #[cfg(test)]
    pub(crate) fn age(&self, by: Duration, which: impl Fn(&T) -> bool) {
        let mut list = self.lock();
        for (at, _) in list.iter_mut().filter(|(_, t)| which(t)) {
            *at = at.checked_sub(by).unwrap();
        }
        list.sort_by_key(|(at, _)| *at);
    }

    /// How many spares `which` accepts.
    #[cfg(test)]
    pub(crate) fn count(&self, which: impl Fn(&T) -> bool) -> usize {
        self.lock().iter().filter(|(_, t)| which(t)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spare_used_last_is_taken_first() {
        let s = Spares::new();
        for i in [2, 4, 5] {
            s.give(i);
        }
        assert_eq!(s.take(|i| i % 2 == 0), Some(4));
        assert_eq!(s.take(|i| i % 2 == 0), Some(2));
        assert_eq!(s.take(|i| i % 2 == 0), None);
        assert_eq!(s.take(|_| true), Some(5));
    }

    #[test]
    fn spares_not_used_lately_go() {
        let s = Spares::new();
        for i in 0..5 {
            s.give(i);
        }
        s.age(IDLE / 2, |_| true);
        // 4 is in use all the time, 0 to 3 are not.
        let four = s.take(|_| true).unwrap();
        s.give(four);
        assert_eq!(s.count(|_| true), 5, "none is old enough");
        s.age(IDLE / 2, |_| true);
        let four = s.take(|_| true).unwrap();
        s.give(four);
        assert_eq!(s.count(|_| true), 1);
        assert_eq!(s.take(|_| true), Some(4));
    }
}
