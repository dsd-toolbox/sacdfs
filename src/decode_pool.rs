// SPDX-License-Identifier: GPL-3.0-or-later

//! The decoder threads' pool: a fixed set of threads taking scoped jobs from one queue, whose
//! idle threads sleep on a condition variable until a job comes (#493).
//!
//! *Why not rayon's pool, as until 0.10.1:* a rayon worker that runs out of jobs goes on looking
//! for more, trying to steal from every other worker and yielding, for about 32 rounds before it
//! sleeps. The engine hands the pool frames as the request thread demultiplexes them, so its
//! threads keep running dry and starting again; on a 20-thread hybrid CPU decoding 6-channel DST,
//! about 3.3T instructions were retired for about 1.8T of decoding, and the spinning threads
//! took cycles from the SMT siblings doing the work. Here a thread without a job blocks at once.
//! *Trade-off:* a job that comes to a sleeping thread waits for the kernel to wake it (some µs),
//! against a frame's decoding of about a millisecond. Work stealing is not needed: jobs are
//! independent and taken in order from one queue.

use std::any::Any;
use std::cell::Cell;
use std::collections::VecDeque;
use std::io;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;

type Job = Box<dyn FnOnce() + Send + 'static>;

/// Numbers pools, so that a thread knows which pool it belongs to.
static NEXT_POOL: AtomicUsize = AtomicUsize::new(1);

thread_local! {
    /// The pool (its number) and index of this thread, if it is a pool thread.
    static WORKER: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

/// A fixed pool of threads for scoped jobs: see the module.
pub struct DecodePool {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
    id: usize,
}

impl std::fmt::Debug for DecodePool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DecodePool").field("threads", &self.threads.len()).finish_non_exhaustive()
    }
}

impl DecodePool {
    /// `threads` threads (0: one per CPU), named by `name` from their index.
    pub fn new(threads: usize, name: impl Fn(usize) -> String) -> io::Result<DecodePool> {
        let n =
            if threads == 0 { std::thread::available_parallelism().map_or(1, |n| n.get()) } else { threads };
        let id = NEXT_POOL.fetch_add(1, Ordering::Relaxed);
        let mut pool = DecodePool { shared: Arc::default(), threads: Vec::with_capacity(n), id };
        for i in 0..n {
            let shared = pool.shared.clone();
            // On an error `pool` is dropped, which ends the threads already started.
            let t = std::thread::Builder::new().name(name(i)).spawn(move || {
                WORKER.with(|w| w.set(Some((id, i))));
                work(&shared);
            })?;
            pool.threads.push(t);
        }
        Ok(pool)
    }

    /// Number of threads.
    pub fn current_num_threads(&self) -> usize {
        self.threads.len()
    }

    /// This thread's index in this pool, if it is one of its threads.
    pub fn current_thread_index(&self) -> Option<usize> {
        WORKER.with(Cell::get).filter(|(p, _)| *p == self.id).map(|(_, i)| i)
    }

    /// Runs `f` on this thread with a scope whose jobs run on the pool, and returns when
    /// they have all run. A panic of `f` or of a job is resumed here once they have.
    ///
    /// Not to be called from a thread of this pool with jobs to wait for: that thread would
    /// wait for jobs queued behind it. The engine calls it from request threads.
    pub fn scope<'env, F, R>(&self, f: F) -> R
    where
        F: for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> R,
    {
        let scope = Scope {
            shared: &self.shared,
            pending: Arc::new(Pending::default()),
            scope: PhantomData,
            env: PhantomData,
        };
        let r = catch_unwind(AssertUnwindSafe(|| f(&scope)));
        let panic = scope.pending.wait();
        match (r, panic) {
            (Err(p), _) | (Ok(_), Some(p)) => resume_unwind(p),
            (Ok(r), None) => r,
        }
    }
}

impl Drop for DecodePool {
    fn drop(&mut self) {
        lock(&self.shared.queue).closed = true;
        self.shared.ready.notify_all();
        // A pool dropped on one of its own threads cannot wait for it: the rest end alone.
        if self.current_thread_index().is_some() {
            return;
        }
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

/// A pool thread: runs jobs until the pool is dropped, asleep while there are none.
fn work(shared: &Shared) {
    loop {
        let job = {
            let mut q = lock(&shared.queue);
            loop {
                if let Some(job) = q.jobs.pop_front() {
                    break job;
                }
                if q.closed {
                    return;
                }
                q = shared.ready.wait(q).unwrap_or_else(|p| p.into_inner());
            }
        };
        // Jobs catch their own panics (`Scope::spawn`).
        job();
    }
}

/// Jobs of a scope not yet run, and the first panic of one.
#[derive(Default)]
struct Pending {
    state: Mutex<(usize, Option<Box<dyn Any + Send>>)>,
    done: Condvar,
}

impl Pending {
    fn add(&self) {
        lock(&self.state).0 += 1;
    }

    fn finish(&self, panic: Option<Box<dyn Any + Send>>) {
        let mut s = lock(&self.state);
        s.0 -= 1;
        if s.1.is_none() {
            s.1 = panic;
        }
        if s.0 == 0 {
            self.done.notify_all();
        }
    }

    /// Waits until no job is left; the first panic.
    fn wait(&self) -> Option<Box<dyn Any + Send>> {
        let mut s = lock(&self.state);
        while s.0 > 0 {
            s = self.done.wait(s).unwrap_or_else(|p| p.into_inner());
        }
        s.1.take()
    }
}

/// Jobs spawned by [`DecodePool::scope`], which may borrow what lives longer than `'scope`.
#[allow(missing_debug_implementations)]
pub struct Scope<'scope, 'env: 'scope> {
    shared: &'scope Shared,
    pending: Arc<Pending>,
    scope: PhantomData<&'scope mut &'scope ()>,
    env: PhantomData<&'env mut &'env ()>,
}

impl<'scope> Scope<'scope, '_> {
    /// Queues `f` to run on a pool thread before the scope ends.
    #[allow(unsafe_code)]
    pub fn spawn<F>(&'scope self, f: F)
    where
        F: FnOnce() + Send + 'scope,
    {
        self.pending.add();
        let pending = self.pending.clone();
        // SAFETY: only the lifetime changes. `DecodePool::scope` does not return, nor unwind,
        // before `Pending::wait` has seen this job finish, and the job has consumed `f` (with
        // everything it borrows for `'scope`) by then. The pool outlives the scope (it is borrowed
        // by it), so a queued job is never dropped unrun: threads leave only once the queue is
        // empty and closed.
        // `f` is boxed on its own, so that the job closure that runs on the pool holds nothing
        // borrowed: were `f` a field of it, the references in `f` would stay protected for the
        // whole call of the job (Miri: Stacked Borrows), up to after `finish` has let the scope
        // return and its borrowed data go (#655). The box is consumed, and with it what `f`
        // borrows, before `finish`.
        let f: Box<dyn FnOnce() + Send + 'static> = unsafe {
            std::mem::transmute::<Box<dyn FnOnce() + Send + 'scope>, Box<dyn FnOnce() + Send + 'static>>(
                Box::new(f),
            )
        };
        let job: Job = Box::new(move || {
            let panic = catch_unwind(AssertUnwindSafe(f)).err();
            pending.finish(panic);
        });
        lock(&self.shared.queue).jobs.push_back(job);
        self.shared.ready.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn jobs_run_on_the_pool_and_borrow() {
        let pool = DecodePool::new(3, |i| format!("test-{i}")).unwrap();
        assert_eq!(pool.current_num_threads(), 3);
        assert!(pool.current_thread_index().is_none());
        let sum = AtomicU32::new(0);
        let on_pool = AtomicU32::new(0);
        pool.scope(|s| {
            for n in 1..=100 {
                let (sum, on_pool, pool) = (&sum, &on_pool, &pool);
                s.spawn(move || {
                    sum.fetch_add(n, Ordering::Relaxed);
                    if pool.current_thread_index().is_some_and(|i| i < 3) {
                        on_pool.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });
        assert_eq!(sum.into_inner(), 5050);
        assert_eq!(on_pool.into_inner(), 100);
    }

    #[test]
    fn a_job_panic_reaches_the_caller_after_the_rest() {
        let pool = DecodePool::new(2, |i| format!("test-{i}")).unwrap();
        let ran = AtomicU32::new(0);
        let r = catch_unwind(AssertUnwindSafe(|| {
            pool.scope(|s| {
                s.spawn(|| panic!("job"));
                for _ in 0..10 {
                    s.spawn(|| {
                        ran.fetch_add(1, Ordering::Relaxed);
                    });
                }
            });
        }));
        assert!(r.is_err());
        assert_eq!(ran.load(Ordering::Relaxed), 10);
        // The pool still works.
        assert_eq!(pool.scope(|_| 7), 7);
        let again = AtomicU32::new(0);
        pool.scope(|s| {
            s.spawn(|| {
                again.fetch_add(1, Ordering::Relaxed);
            });
        });
        assert_eq!(again.into_inner(), 1);
    }

    #[test]
    fn zero_threads_is_one_per_cpu_and_drop_ends_them() {
        let pool = DecodePool::new(0, |i| format!("test-{i}")).unwrap();
        assert!(pool.current_num_threads() >= 1);
        drop(pool);
    }
}
