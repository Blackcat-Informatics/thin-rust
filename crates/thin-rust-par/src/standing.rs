// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Worker threads that live as long as their pool, and the queues they take work from.

// Each queue's `pending` count changes under that queue's lock, so the guards are held to the
// end of their blocks on purpose.

use core::sync::atomic::{AtomicUsize, Ordering};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;

use crate::busy;
use crate::claim::{Body, Claimer};
use crate::error::PoolError;
use crate::in_place;
use crate::kernel::{JobId, JobRef, Region, fork, scoped_region};
use crate::slot::{Slots, finished, lock};
use crate::worker::{self, Crew, StartHandler};

/// Jobs a worker's own queue holds before it grows. Nested joins of the sort stay well below
/// it, so a `join` in a steady state allocates nothing.
const LOCAL_CAPACITY: usize = 256;

/// Plan invitations the shared queue holds before it grows. A plan posts at most one fewer
/// than the pool's threads, and idle workers drain stale ones, so a steady state stays well
/// below it.
const SHARED_CAPACITY: usize = 1024;

struct Queue {
    /// Plans any idle worker may help with.
    shared: VecDeque<Arc<Region>>,
    /// Plans one worker must take part in, by worker index. Only the broadcast that holds
    /// the gate posts here, and unless a panic cancels it, it returns only after every copy
    /// was taken, so each queue holds at most one live plan. A cancelled broadcast's copies
    /// stay until their workers take them and find the plan exhausted.
    directed: Vec<VecDeque<Arc<Region>>>,
    /// Whether a broadcast holds the pool's broadcast gate.
    broadcasting: bool,
    shutdown: bool,
}

/// One worker's queue of jobs and a count of them that idle workers read without locking, so
/// that looking for work does not contend with the owner.
#[repr(align(128))]
struct Local {
    jobs: Mutex<VecDeque<JobRef>>,
    len: AtomicUsize,
}

/// What the workers and the pool handle share.
pub(crate) struct Standing {
    threads: usize,
    queue: Mutex<Queue>,
    wake: Condvar,
    /// Workers waiting for the broadcast gate, woken when it opens or when a broadcast hands
    /// them a directed plan. Kept apart from `wake`, so a wake meant for an idle worker is
    /// never spent on one of them.
    gate: Condvar,
    /// Workers asleep waiting for a plan, kept under `queue`'s lock and read without it.
    idle: AtomicUsize,
    /// The closures each worker's own `join` calls queued, which idle workers steal from the
    /// front; the owner pushes and takes back at the end.
    locals: Vec<Local>,
    /// Items queued, so a worker that polls before sleeping sees new work without the lock.
    pending: AtomicUsize,
    /// Idle workers polling for work instead of sleeping.
    spinners: AtomicUsize,
    start: Option<StartHandler>,
}

impl Standing {
    /// Invite `copies` idle workers to help with `region`, waking as many sleepers.
    fn post(&self, region: &Arc<Region>, copies: usize) {
        {
            let mut queue = lock(&self.queue);
            queue.shared.extend((0..copies).map(|_| Arc::clone(region)));
            self.pending.fetch_add(copies, Ordering::Release);
        }
        // Read after the push: a worker that slept before it is counted, and one that has
        // not yet slept finds the plan queued when it looks.
        let idle = self.idle.load(Ordering::Relaxed);
        for _ in 0..copies.min(idle) {
            self.wake.notify_one();
        }
    }

    /// Queue `job` on worker `index`'s own queue, where idle workers steal it from.
    fn push_local(&self, index: usize, job: JobRef) {
        {
            let local = &self.locals[index];
            let mut jobs = lock(&local.jobs);
            jobs.push_back(job);
            local.len.fetch_add(1, Ordering::Release);
            self.pending.fetch_add(1, Ordering::Release);
        }
        self.wake_for_job();
    }

    /// Take `job` back from worker `index`'s own queue if no worker has stolen it. Jobs that
    /// nested joins queue are taken back in reverse order, so an unstolen job is the last.
    fn take_local(&self, index: usize, job: JobId) -> Option<JobRef> {
        let local = &self.locals[index];
        let mut jobs = lock(&local.jobs);
        let taken = jobs.pop_back_if(|queued| queued.id() == job)?;
        local.len.fetch_sub(1, Ordering::Relaxed);
        self.pending.fetch_sub(1, Ordering::Relaxed);
        Some(taken)
    }

    /// Take the oldest job from another worker's queue without waiting for its lock.
    fn steal(&self, index: usize) -> Option<JobRef> {
        // Thieves that start at different victims do not all contend for the same one.
        let first = self.pending.load(Ordering::Relaxed).wrapping_mul(index | 1);
        for step in 1..self.threads {
            let victim = (index + (first + step) % (self.threads - 1) + 1) % self.threads;
            let local = &self.locals[victim];
            if local.len.load(Ordering::Acquire) > 0
                && let Ok(mut jobs) = local.jobs.try_lock()
                && let Some(job) = jobs.pop_front()
            {
                local.len.fetch_sub(1, Ordering::Relaxed);
                self.pending.fetch_sub(1, Ordering::Relaxed);
                return Some(job);
            }
        }
        None
    }

    /// Run one job stolen from another worker's queue, if any; whether one ran.
    fn run_stolen(&self, index: usize) -> bool {
        self.steal(index).map(JobRef::run).is_some()
    }

    /// Wake a sleeper for a queued job unless a polling worker will take it.
    ///
    /// The `spinners` read is relaxed, so on a weakly ordered target it may miss a worker
    /// that has just stopped polling and is about to look at the queues. The cost is only a
    /// missed wake: the job stays queued, its owner takes it back and runs it in place
    /// (`take_local`), and the next push or the sleeper's final look at the queues finds it.
    /// No result changes and nothing waits on the missed wake, so a full fence on the push
    /// path, paid on every `join`, buys nothing.
    fn wake_for_job(&self) {
        if self.spinners.load(Ordering::Relaxed) == 0 && self.idle.load(Ordering::Relaxed) > 0 {
            self.wake_one();
        }
    }

    /// Wake one sleeper. Taking the queue lock first orders the wake after any sleeper's
    /// check of `pending` and before its wait, so the wake cannot be lost.
    fn wake_one(&self) {
        drop(lock(&self.queue));
        self.wake.notify_one();
    }

    /// Hand `region` to each worker but `except`, which must each take part once.
    fn post_directed(&self, region: &Arc<Region>, except: usize) {
        {
            let mut queue = lock(&self.queue);
            for (index, directed) in queue.directed.iter_mut().enumerate() {
                if index != except {
                    directed.push_back(Arc::clone(region));
                    self.pending.fetch_add(1, Ordering::Release);
                }
            }
        }
        self.wake.notify_all();
        self.gate.notify_all();
    }

    /// Take the pool's broadcast gate for worker `index`, which belongs to this pool and is
    /// inside no plan, taking part in the broadcast that holds the gate while waiting.
    ///
    /// A broadcast needs every other worker to take its directed copy, and its owner takes
    /// no other work until they have. Two broadcasts in flight at once could each wait for
    /// the other's owner, so one holds the gate at a time, and it is taken before any copy
    /// is posted. A worker waiting here takes the copy the holder posts to it, so the holder
    /// never waits on a waiter.
    fn enter_broadcast(&self, index: usize) -> BroadcastGate<'_> {
        let mut queue = lock(&self.queue);
        loop {
            if !queue.broadcasting {
                queue.broadcasting = true;
                return BroadcastGate(self);
            }
            if let Some(region) = queue.directed[index].pop_front() {
                self.pending.fetch_sub(1, Ordering::Relaxed);
                drop(queue);
                region.participate();
                queue = lock(&self.queue);
            } else {
                // The gate and the directed queue change under this lock, and both changes
                // notify `gate` after them, so the wake cannot be lost.
                queue = self
                    .gate
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    pub(crate) const fn threads(&self) -> usize {
        self.threads
    }

    /// Start the workers. Returns what they share and the handles that stop them on drop.
    pub(crate) fn start(
        threads: usize,
        start: Option<StartHandler>,
    ) -> Result<(Arc<Self>, Handles), PoolError> {
        // Every table sized by the thread count is reserved first, so a count no allocator
        // can hold is a typed refusal before any thread starts.
        let mut directed = Vec::new();
        directed
            .try_reserve_exact(threads)
            .map_err(PoolError::Allocation)?;
        let mut locals = Vec::new();
        locals
            .try_reserve_exact(threads)
            .map_err(PoolError::Allocation)?;
        let mut started = Vec::new();
        started
            .try_reserve_exact(threads)
            .map_err(PoolError::Allocation)?;
        directed.extend((0..threads).map(|_| VecDeque::with_capacity(1)));
        locals.extend((0..threads).map(|_| Local {
            jobs: Mutex::new(VecDeque::with_capacity(LOCAL_CAPACITY)),
            len: AtomicUsize::new(0),
        }));
        let shared = Arc::new(Self {
            threads,
            queue: Mutex::new(Queue {
                shared: VecDeque::with_capacity(SHARED_CAPACITY),
                directed,
                broadcasting: false,
                shutdown: false,
            }),
            wake: Condvar::new(),
            gate: Condvar::new(),
            idle: AtomicUsize::new(0),
            locals,
            pending: AtomicUsize::new(0),
            spinners: AtomicUsize::new(0),
            start,
        });
        // Built first, so that a failed spawn below drops it, which stops the workers
        // already started.
        let mut handles = Handles {
            shared: Arc::clone(&shared),
            started,
        };
        for index in 0..threads {
            let own = Arc::clone(&shared);
            let handle = std::thread::Builder::new()
                .name(format!("thin-rust-par-{index}"))
                .spawn(move || worker_main(&own, index))
                .map_err(PoolError::Spawn)?;
            handles.started.push(handle);
        }
        Ok((shared, handles))
    }

    /// Run `body` from a worker of this pool: it takes part, and idle workers are invited.
    /// Returns once every chunk is done and resumes the first panic.
    pub(crate) fn run(&self, total: usize, body: &Body<'_>) {
        let helpers = (total - 1).min(self.threads - 1);
        scoped_region(total, body, true, |region| self.post(region, helpers));
    }

    /// Run `f` on a worker and wait for it, from a thread that is not one.
    pub(crate) fn ship<R: Send>(&self, f: impl FnOnce() -> R + Send) -> R {
        let job = Mutex::new(Some(f));
        let out = Mutex::new(None);
        let body = |claimer: &Claimer<'_>| {
            if claimer.claim().is_some() {
                let f = lock(&job).take();
                if let Some(f) = f {
                    let value = f();
                    *lock(&out) = Some(value);
                }
            }
        };
        scoped_region(1, &body, false, |region| self.post(region, 1));
        finished(out)
    }

    /// Run `a` on this worker and `b` on an idle one, or both here if none takes `b`.
    pub(crate) fn join<RA, RB: Send>(
        &self,
        index: usize,
        a: impl FnOnce() -> RA,
        b: impl FnOnce() -> RB + Send,
    ) -> (RA, RB) {
        if self.threads == 1 || self.idle.load(Ordering::Relaxed) == 0 {
            return in_place::join(a, b);
        }
        let (left, right) = fork(
            a,
            // `b` runs marked busy whichever thread takes it.
            || busy::run_busy(b),
            |job| self.push_local(index, job),
            |job| self.take_local(index, job),
            // Stolen: run queued jobs of other workers while it finishes.
            || self.run_stolen(index),
        );
        in_place::settle_pair(left, right)
    }

    /// Run `f` once on every worker, from the worker `me`, which is inside no plan.
    pub(crate) fn broadcast<R: Send>(&self, me: usize, f: &(dyn Fn(usize) -> R + Sync)) -> Vec<R> {
        // Liveness: the gate holder waits only for every other worker to take its directed
        // copy and finish `f`. A worker that is idle or waits for the gate takes the copy. A
        // worker with other work returns to one of those: that work is a chunk, a joined
        // closure or a plan it owns, none of which may broadcast (they are busy), and each
        // completes by running its own chunks and jobs. `f` runs busy too, so a broadcast
        // inside it is refused and does not wait for the gate its own thread holds. Only an
        // `install` closure that blocks outside the pool can hold a worker away.
        let _gate = self.enter_broadcast(me);
        // Dropped with its values under `catch_unwind` if `f` panics, so a result whose
        // destructor panics cannot start a second unwind.
        let slots = Slots::new(self.threads);
        let body = |claimer: &Claimer<'_>| {
            if claimer.claim().is_some()
                && let Some(index) = worker::current_index()
            {
                slots.put(index, busy::run_busy(|| f(index)));
            }
        };
        scoped_region(self.threads, &body, true, |region| {
            self.post_directed(region, me);
        });
        slots.into_vec()
    }
}

/// The threads of a standing pool. Dropping it stops and joins them.
pub(crate) struct Handles {
    shared: Arc<Standing>,
    started: Vec<JoinHandle<()>>,
}

impl Drop for Handles {
    fn drop(&mut self) {
        lock(&self.shared.queue).shutdown = true;
        self.shared.wake.notify_all();
        let current = std::thread::current().id();
        for handle in self.started.drain(..) {
            // The last owner of a pool can be one of its own workers. A thread cannot join
            // itself, so that worker ends when it returns to its loop and sees the flag.
            if handle.thread().id() == current {
                continue;
            }
            // A worker catches every panic of a plan and stops the process on one of a start
            // handler, so a failed join has nothing to report from a destructor.
            drop(handle.join());
        }
    }
}

/// The pool's broadcast gate, held by one broadcast and opened on drop, including an unwind.
struct BroadcastGate<'a>(&'a Standing);

impl Drop for BroadcastGate<'_> {
    fn drop(&mut self) {
        lock(&self.0.queue).broadcasting = false;
        self.0.gate.notify_all();
    }
}

/// How many times an idle worker looks for new work before it sleeps.
const SPIN_ROUNDS: u32 = 4096;

/// What an idle worker takes from the queue.
enum Work {
    Region(Arc<Region>),
    Job(JobRef),
}

/// Take the next directed or shared plan for worker `index`, if any is queued.
fn pop_work(shared: &Standing, queue: &mut Queue, index: usize) -> Option<Work> {
    let region = queue.directed[index]
        .pop_front()
        .or_else(|| queue.shared.pop_front())?;
    shared.pending.fetch_sub(1, Ordering::Relaxed);
    Some(Work::Region(region))
}

/// Take queued work without blocking on a lock another thread holds.
fn poll_work(shared: &Standing, index: usize) -> Option<Work> {
    if let Some(job) = shared.steal(index) {
        return Some(Work::Job(job));
    }
    let mut queue = shared.queue.try_lock().ok()?;
    pop_work(shared, &mut queue, index)
}

/// The next plan or job this worker should run, waiting for one; `None` once the pool is
/// shutting down.
///
/// A worker that finishes work looks for more without the queue lock, so that workers that
/// finish together do not queue up on it. Only one about to sleep takes the lock.
fn next_work(shared: &Standing, index: usize) -> Option<Work> {
    loop {
        if shared.pending.load(Ordering::Acquire) > 0
            && let Some(work) = poll_work(shared, index)
        {
            return Some(work);
        }
        shared.idle.fetch_add(1, Ordering::Relaxed);
        // Plans arrive in bursts, and waking a sleeper costs far more than a short plan
        // takes, so an idle worker polls for queued work before sleeping. Polling reads
        // counters and takes a lock only when work is visible, so many pollers do not
        // contend with the workers that queue it.
        shared.spinners.fetch_add(1, Ordering::AcqRel);
        for _ in 0..SPIN_ROUNDS {
            if shared.pending.load(Ordering::Acquire) > 0
                && let Some(work) = poll_work(shared, index)
            {
                shared.idle.fetch_sub(1, Ordering::Relaxed);
                // Keep the chain of pollers going: the next one finds its work without
                // a wake and a sleeper is woken when none polls.
                if shared.spinners.fetch_sub(1, Ordering::AcqRel) == 1
                    && shared.pending.load(Ordering::Relaxed) > 0
                {
                    shared.wake_one();
                }
                return Some(work);
            }
            std::hint::spin_loop();
        }
        shared.spinners.fetch_sub(1, Ordering::AcqRel);
        let mut queue = lock(&shared.queue);
        let found = if queue.shutdown {
            shared.idle.fetch_sub(1, Ordering::Relaxed);
            return None;
        } else if let Some(work) = pop_work(shared, &mut queue, index) {
            Some(work)
        } else {
            shared.steal(index).map(Work::Job)
        };
        if let Some(work) = found {
            shared.idle.fetch_sub(1, Ordering::Relaxed);
            return Some(work);
        }
        drop(
            shared
                .wake
                .wait(queue)
                .unwrap_or_else(PoisonError::into_inner),
        );
        shared.idle.fetch_sub(1, Ordering::Relaxed);
    }
}

fn worker_main(shared: &Arc<Standing>, index: usize) {
    worker::enter(Crew::Standing(Arc::clone(shared)), index, || {
        worker::start(shared.start.as_ref(), index);
        while let Some(work) = next_work(shared, index) {
            match work {
                Work::Region(region) => region.participate(),
                Work::Job(job) => job.run(),
            }
        }
    });
}
