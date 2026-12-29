// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The pool a caller owns, and the work that runs on the pool of the current thread.

use core::fmt;
use core::sync::atomic::AtomicUsize;
use std::sync::Arc;

use crate::busy;
use crate::claim::{Body, Claimer};
use crate::error::PoolError;
use crate::scoped::Scoped;
#[cfg(not(target_family = "wasm"))]
use crate::standing::{Handles, Standing};
use crate::worker::{self, Crew, StartHandler};

/// Builds a [`Pool`].
#[derive(Clone)]
pub struct PoolBuilder {
    threads: usize,
    scoped: bool,
    start: Option<StartHandler>,
}

impl fmt::Debug for PoolBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PoolBuilder")
            .field("threads", &self.threads)
            .field("scoped", &self.scoped)
            .field("start_handler", &self.start.is_some())
            .finish()
    }
}

impl PoolBuilder {
    /// Keep no standing threads: start threads for each piece of work and end them with it.
    ///
    /// The results are the same and the pool uses only safe code. A plan costs more to
    /// start, no thread waits between plans, and state in a thread-local ends with the plan.
    #[must_use]
    pub const fn scoped(mut self) -> Self {
        self.scoped = true;
        self
    }

    /// A closure that each worker runs once on its own thread, with its index, before it
    /// takes any work. It sets up state of the thread, such as a floating-point environment.
    ///
    /// The handler must not panic: a worker that cannot be set up stops the process. In
    /// WebAssembly there is no worker thread, so the handler does not run.
    #[must_use]
    pub fn start_handler(mut self, handler: impl Fn(usize) + Send + Sync + 'static) -> Self {
        self.start = Some(Arc::new(handler));
        self
    }

    /// Build the pool, and start its threads unless it is [`scoped`](Self::scoped).
    ///
    /// # Errors
    ///
    /// * [`PoolError::ZeroThreads`] for a count of zero.
    /// * [`PoolError::Allocation`] when the tables for that many workers cannot be
    ///   allocated. No thread has started then.
    /// * [`PoolError::Spawn`] when the system refuses a thread. The threads already started
    ///   are stopped.
    pub fn build(self) -> Result<Pool, PoolError> {
        if self.threads == 0 {
            return Err(PoolError::ZeroThreads);
        }
        #[cfg(not(target_family = "wasm"))]
        if !self.scoped {
            let (crew, handles) = Standing::start(self.threads, self.start)?;
            return Ok(Pool {
                crew: Crew::Standing(crew),
                _handles: Some(handles),
            });
        }
        Ok(Pool {
            crew: Crew::Scoped(Arc::new(Scoped::new(self.threads, self.start)?)),
            #[cfg(not(target_family = "wasm"))]
            _handles: None,
        })
    }
}

/// A fixed number of worker threads that run parallel work.
///
/// Dropping the pool stops and joins its threads.
pub struct Pool {
    crew: Crew,
    /// Stops and joins the standing threads on drop.
    #[cfg(not(target_family = "wasm"))]
    _handles: Option<Handles>,
}

impl fmt::Debug for Pool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pool")
            .field("threads", &self.threads())
            .finish_non_exhaustive()
    }
}

impl Pool {
    /// A pool of `threads` standing workers.
    ///
    /// # Errors
    ///
    /// As [`PoolBuilder::build`].
    pub fn new(threads: usize) -> Result<Self, PoolError> {
        Self::builder(threads).build()
    }

    /// A builder for a pool of `threads` workers.
    #[must_use]
    pub const fn builder(threads: usize) -> PoolBuilder {
        PoolBuilder {
            threads,
            scoped: false,
            start: None,
        }
    }

    /// The number of workers. In WebAssembly it is one, whatever was requested.
    #[must_use]
    pub fn threads(&self) -> usize {
        self.crew.threads()
    }

    /// Run `f` on a worker of this pool and return what it returns.
    ///
    /// Parallel work that `f` starts runs on this pool. Inside `f`,
    /// [`current_num_threads`] is the size of this pool and [`current_thread_index`] is
    /// `Some`. `f` runs in place on a worker of this pool, on a
    /// [`scoped`](PoolBuilder::scoped) pool without a start handler, and in WebAssembly.
    ///
    /// # Errors
    ///
    /// * [`PoolError::NestedInstall`] on a worker of a different pool.
    /// * [`PoolError::Spawn`] when a scoped pool with a start handler is refused the thread
    ///   for `f`.
    ///
    /// # Panics
    ///
    /// Resumes a panic that `f` raised.
    pub fn install<R: Send>(&self, f: impl FnOnce() -> R + Send) -> Result<R, PoolError> {
        if let Some((crew, _)) = worker::current() {
            return if crew.is(&self.crew) {
                Ok(f())
            } else {
                Err(PoolError::NestedInstall)
            };
        }
        match &self.crew {
            #[cfg(not(target_family = "wasm"))]
            Crew::Standing(crew) => Ok(crew.ship(f)),
            Crew::Scoped(crew) => crew.install(f),
        }
    }

    /// Run `f` once on every worker of this pool, with the worker's index, and return the
    /// results in worker order.
    ///
    /// # Errors
    ///
    /// As [`install`](Self::install) and the free function [`broadcast`]. On a
    /// [`scoped`](PoolBuilder::scoped) pool, a call from outside every pool returns
    /// [`PoolError::BroadcastWorkersBusy`] at once when a worker is in use, without waiting.
    ///
    /// # Panics
    ///
    /// Resumes a panic that `f` raised.
    pub fn broadcast<R: Send>(&self, f: impl Fn(usize) -> R + Sync) -> Result<Vec<R>, PoolError> {
        // A thread outside every pool can be busy too, with the second closure of a `join`
        // or a chunk that runs in place. The worker that `install` chooses does not carry
        // that mark, so it is read here.
        let outside = worker::current().is_none();
        if outside && busy::is_busy() {
            return Err(PoolError::BroadcastInsidePlan);
        }
        if outside {
            match &self.crew {
                // It refuses at once rather than wait behind another install.
                Crew::Scoped(crew) => return crew.broadcast_from_outside(&f),
                #[cfg(not(target_family = "wasm"))]
                Crew::Standing(_) => {}
            }
        }
        self.install(|| broadcast(&f))?
    }
}

/// The number of threads that parallel work started here runs on: the size of the pool the
/// current thread works for, or one outside every pool.
#[must_use]
pub fn current_num_threads() -> usize {
    worker::current_threads().unwrap_or(1)
}

/// The index of the current thread among the workers of its pool, or `None` outside every
/// pool.
#[must_use]
pub fn current_thread_index() -> Option<usize> {
    worker::current_index()
}

/// Run a chunk plan: `body` runs once on each thread that takes part, and claims chunk
/// indexes until none is left.
pub(crate) fn run_region(total: usize, body: &Body<'_>) {
    if total == 0 {
        return;
    }
    // Every route runs the body marked busy, the owner's share included, so whether a
    // `broadcast` inside a chunk is refused does not depend on the thread that runs it.
    let marked = |claimer: &Claimer<'_>| busy::run_busy(|| body(claimer));
    match worker::current() {
        Some((crew, _)) if total > 1 && crew.threads() > 1 => match crew {
            #[cfg(not(target_family = "wasm"))]
            Crew::Standing(crew) => crew.run(total, &marked),
            Crew::Scoped(crew) => crew.run(total, &marked),
        },
        _ => marked(&Claimer::new(&AtomicUsize::new(0), total)),
    }
}

/// Run `a` and `b`, `b` on an idle worker if there is one and in place otherwise, and return
/// both results. Outside every pool both run in place.
///
/// Nested calls cannot deadlock: the caller waits for `b` only while another thread runs it.
///
/// # Panics
///
/// Resumes a panic of a closure after both have finished, that of `a` first. Under
/// `panic = "abort"` a panic ends the process at once.
pub fn join<A, B, RA, RB>(a: A, b: B) -> (RA, RB)
where
    A: FnOnce() -> RA + Send,
    B: FnOnce() -> RB + Send,
    RA: Send,
    RB: Send,
{
    match worker::current() {
        #[cfg(not(target_family = "wasm"))]
        Some((Crew::Standing(crew), index)) => crew.join(index, a, b),
        Some((Crew::Scoped(crew), _)) => crew.join(a, b),
        None => crate::in_place::join(a, b),
    }
}

/// Run `f` once on every worker of the current pool, with the worker's index, and return the
/// results in worker order. Outside every pool `f` runs once, in place, with index zero.
///
/// It sets up or reads state of each thread. An `f` that waits for the `f` of another worker
/// may wait for ever if that worker is busy. Broadcasts of a standing pool run one at a time,
/// and concurrent callers all complete. A [`scoped`](PoolBuilder::scoped) pool takes all of
/// its workers for a broadcast or refuses it, and does not wait for a worker in use.
///
/// # Errors
///
/// * [`PoolError::BroadcastInsidePlan`] inside a chunk of a plan, the second closure of a
///   [`join`] or another broadcast.
/// * [`PoolError::BroadcastWorkersBusy`] when another thread uses a worker of a scoped pool.
///   `f` has not run.
/// * [`PoolError::Spawn`] when a scoped pool is refused a thread. `f` may have run on
///   others.
///
/// # Panics
///
/// Resumes a panic that `f` raised.
pub fn broadcast<R: Send>(f: impl Fn(usize) -> R + Sync) -> Result<Vec<R>, PoolError> {
    // Checked first, so that the refusal depends on neither the thread nor the pool.
    if busy::is_busy() {
        return Err(PoolError::BroadcastInsidePlan);
    }
    match worker::current() {
        #[cfg(not(target_family = "wasm"))]
        Some((Crew::Standing(crew), me)) => Ok(crew.broadcast(me, &f)),
        Some((Crew::Scoped(crew), me)) => crew.broadcast(me, &f),
        None => Ok(vec![busy::run_busy(|| f(0))]),
    }
}
