// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The base path: a pool of seats that starts scoped threads for each piece of work.
//!
//! It holds no unsafe code and is built on every target. On a target without threads it has
//! one seat, starts nothing and runs all work in order on the calling thread.

use core::any::Any;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{Builder, ScopedJoinHandle};

use crate::busy;
use crate::claim::{Body, Claimer};
use crate::error::PoolError;
use crate::in_place::{self, dispose};
use crate::slot::{Slots, lock};
use crate::worker::{self, Crew, StartHandler};

/// Whether this target can start threads.
const HAS_THREADS: bool = cfg!(not(target_family = "wasm"));

/// A pool that has no standing threads.
pub(crate) struct Scoped {
    threads: usize,
    /// The indexes no running thread holds.
    free: Mutex<Vec<usize>>,
    /// Woken when an index is free again.
    freed: Condvar,
    start: Option<StartHandler>,
}

/// The right to run one thread, under one index, until dropped.
struct Seat<'a> {
    pool: &'a Scoped,
    index: usize,
}

impl Drop for Seat<'_> {
    fn drop(&mut self) {
        lock(&self.pool.free).push(self.index);
        self.pool.freed.notify_one();
    }
}

impl Scoped {
    pub(crate) fn new(threads: usize, start: Option<StartHandler>) -> Result<Self, PoolError> {
        let threads = if HAS_THREADS { threads } else { 1 };
        let mut free = Vec::new();
        free.try_reserve_exact(threads)
            .map_err(PoolError::Allocation)?;
        free.extend((0..threads).rev());
        Ok(Self {
            threads,
            free: Mutex::new(free),
            freed: Condvar::new(),
            start,
        })
    }

    pub(crate) const fn threads(&self) -> usize {
        self.threads
    }

    /// Take a free seat, if there is one.
    fn try_seat(&self) -> Option<Seat<'_>> {
        let index = lock(&self.free).pop()?;
        Some(Seat { pool: self, index })
    }

    /// Wait for a free seat.
    fn seat(&self) -> Seat<'_> {
        let mut free = lock(&self.free);
        loop {
            if let Some(index) = free.pop() {
                return Seat { pool: self, index };
            }
            free = self
                .freed
                .wait(free)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Run `f` on a thread that just started, as the worker with `index`.
    fn work<R>(self: &Arc<Self>, index: usize, f: impl FnOnce() -> R) -> R {
        worker::enter(Crew::Scoped(Arc::clone(self)), index, || {
            worker::start(self.start.as_ref(), index);
            f()
        })
    }

    /// Run `f` as a worker, from a thread that is not one: in place, or on a new thread if
    /// a start handler has state to set up there.
    pub(crate) fn install<R: Send>(
        self: &Arc<Self>,
        f: impl FnOnce() -> R + Send,
    ) -> Result<R, PoolError> {
        let seat = self.seat();
        if !HAS_THREADS || self.start.is_none() {
            let crew = Crew::Scoped(Arc::clone(self));
            return Ok(busy::run_free(|| worker::enter(crew, seat.index, f)));
        }
        let outcome = std::thread::scope(|scope| {
            Builder::new()
                .spawn_scoped(scope, move || {
                    let seat = seat;
                    self.work(seat.index, f)
                })
                .map(ScopedJoinHandle::join)
        });
        match outcome.map_err(PoolError::Spawn)? {
            Ok(value) => Ok(value),
            Err(payload) => resume_unwind(payload),
        }
    }

    /// Run `body` as a plan of `total` chunks from a worker, which takes part. Threads start
    /// for the free seats; a thread the system refuses leaves its chunks to the others.
    pub(crate) fn run(self: &Arc<Self>, total: usize, body: &Body<'_>) {
        let next = AtomicUsize::new(0);
        let raised = Raised::default();
        let take_part = || {
            let claimer = Claimer::new(&next, total);
            if let Err(payload) = catch_unwind(AssertUnwindSafe(|| body(&claimer))) {
                claimer.cancel();
                raised.keep_first(payload);
            }
        };
        let take_part = &take_part;
        std::thread::scope(|scope| {
            for _ in 1..total.min(self.threads) {
                if next.load(Ordering::Relaxed) >= total {
                    break;
                }
                let Some(seat) = self.try_seat() else { break };
                let started = Builder::new().spawn_scoped(scope, move || {
                    let seat = seat;
                    self.work(seat.index, take_part);
                });
                if started.is_err() {
                    break;
                }
            }
            take_part();
        });
        raised.resume();
    }

    /// Run `a` here and `b` on a thread of its own if a seat is free, else both here.
    pub(crate) fn join<RA, RB: Send>(
        self: &Arc<Self>,
        a: impl FnOnce() -> RA,
        b: impl FnOnce() -> RB + Send,
    ) -> (RA, RB) {
        let Some(seat) = self.try_seat() else {
            return in_place::join(a, b);
        };
        // The closure and its result stay here, so that `b` survives a refused thread.
        let waiting = Mutex::new(Some(b));
        let finished = Mutex::new(None);
        let run_b = || {
            let b = lock(&waiting).take();
            if let Some(b) = b {
                let outcome = catch_unwind(AssertUnwindSafe(|| busy::run_busy(b)));
                *lock(&finished) = Some(outcome);
            }
        };
        let run_b = &run_b;
        let left = std::thread::scope(|scope| {
            // A refused thread drops the seat, and `b` runs here below.
            drop(Builder::new().spawn_scoped(scope, move || {
                let seat = seat;
                self.work(seat.index, run_b);
            }));
            catch_unwind(AssertUnwindSafe(a))
        });
        run_b();
        #[expect(
            clippy::expect_used,
            reason = "`run_b` stores an outcome whenever it takes the closure"
        )]
        let right = finished
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
            .expect("INVARIANT: the closure ran on its thread or here");
        in_place::settle_pair(left, right)
    }

    /// Take every seat but those that the caller holds, `held` in number, for one broadcast.
    /// It takes all of them under one lock or none, and never waits: a seat in use is not
    /// shared, so no two live threads report the same worker index.
    fn claim_rest(&self, held: usize) -> Result<Vec<Seat<'_>>, PoolError> {
        let mut free = lock(&self.free);
        if free.len() + held < self.threads {
            return Err(PoolError::BroadcastWorkersBusy);
        }
        Ok(free
            .drain(..)
            .map(|index| Seat { pool: self, index })
            .collect())
    }

    /// A broadcast from a thread outside every pool, which holds no seat. It takes the seats
    /// of all workers at once, so of two such calls on an idle pool one always runs.
    pub(crate) fn broadcast_from_outside<R: Send>(
        self: &Arc<Self>,
        f: &(dyn Fn(usize) -> R + Sync),
    ) -> Result<Vec<R>, PoolError> {
        let mut rest = self.claim_rest(0)?;
        let Some(seat) = rest.pop() else {
            return Err(PoolError::BroadcastWorkersBusy);
        };
        if !HAS_THREADS || self.start.is_none() {
            let crew = Crew::Scoped(Arc::clone(self));
            return busy::run_free(|| {
                worker::enter(crew, seat.index, || self.broadcast_on(seat.index, rest, f))
            });
        }
        let outcome = std::thread::scope(|scope| {
            Builder::new()
                .spawn_scoped(scope, move || {
                    let seat = seat;
                    self.work(seat.index, || self.broadcast_on(seat.index, rest, f))
                })
                .map(ScopedJoinHandle::join)
        });
        match outcome.map_err(PoolError::Spawn)? {
            Ok(value) => value,
            Err(payload) => resume_unwind(payload),
        }
    }

    /// A broadcast from the worker `me`, which holds its own seat. When another seat is in
    /// use it returns [`PoolError::BroadcastWorkersBusy`] and no callback runs.
    pub(crate) fn broadcast<R: Send>(
        self: &Arc<Self>,
        me: usize,
        f: &(dyn Fn(usize) -> R + Sync),
    ) -> Result<Vec<R>, PoolError> {
        self.broadcast_on(me, self.claim_rest(1)?, f)
    }

    /// Run `f` once for each index: here for `me`, and on a new thread for each seat in
    /// `rest`, which holds every other index.
    fn broadcast_on<R: Send>(
        self: &Arc<Self>,
        me: usize,
        rest: Vec<Seat<'_>>,
        f: &(dyn Fn(usize) -> R + Sync),
    ) -> Result<Vec<R>, PoolError> {
        let slots = Slots::new(self.threads);
        let raised = Raised::default();
        let run =
            |index: usize| match catch_unwind(AssertUnwindSafe(|| busy::run_busy(|| f(index)))) {
                Ok(value) => slots.put(index, value),
                Err(payload) => raised.keep_first(payload),
            };
        let run = &run;
        let started = std::thread::scope(|scope| {
            for seat in rest {
                Builder::new().spawn_scoped(scope, move || {
                    let seat = seat;
                    self.work(seat.index, || run(seat.index));
                })?;
            }
            run(me);
            Ok(())
        });
        raised.resume();
        started.map_err(PoolError::Spawn)?;
        Ok(slots.into_vec())
    }
}

/// The first panic that the threads of one piece of work raised.
#[derive(Default)]
struct Raised(Mutex<Option<Box<dyn Any + Send>>>);

impl Raised {
    /// Keep the first payload and drop a later one.
    fn keep_first(&self, payload: Box<dyn Any + Send>) {
        let surplus = {
            let mut first = lock(&self.0);
            if first.is_none() {
                *first = Some(payload);
                None
            } else {
                Some(payload)
            }
        };
        dispose(surplus);
    }

    /// Resume the panic that was kept, if any.
    fn resume(self) {
        let first = self.0.into_inner().unwrap_or_else(PoisonError::into_inner);
        if let Some(payload) = first {
            resume_unwind(payload);
        }
    }
}
