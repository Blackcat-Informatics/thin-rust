// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The one module with unsafe code: a standing worker runs a closure that borrows from the
//! frame of the thread that waits for it.
//!
//! # Why this form
//!
//! `std::thread::scope` needs no unsafe code, but it starts threads for every plan. A
//! standing worker exists before the closure does, and no lifetime in safe Rust can state
//! that the closure outlives the worker's use of it. `OPTIMIZATIONS.md` gives the measured
//! gain. The module `scoped` does the same work in safe code and is built on every target.
//!
//! # What the rest of the crate can do
//!
//! Every item that leaves this module is safe to use in any way. A caller that loses a
//! [`JobRef`] or never drives a [`Region`] can make its owner wait for ever, and cannot make
//! a thread touch a frame that has ended.
//!
//! * [`scoped_region`] holds the borrow of a plan body. It returns or unwinds only when all
//!   chunks are claimed and no helper is registered. A helper registers under the same lock,
//!   and only while a chunk is unclaimed.
//! * [`fork`] holds a closure and its result. It returns or unwinds only when the one
//!   [`JobRef`] is used up: run, dropped or handed back.

use core::any::Any;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::Thread;

use crate::claim::{Body, Claimer};
use crate::in_place::dispose;
use crate::slot::lock;

/// A panic payload, as `catch_unwind` returns it.
type Payload = Box<dyn Any + Send + 'static>;

/// A plan body with its borrow lifetime erased.
struct Erased(*const Body<'static>);

// SAFETY: the pointee is `Sync`, so any thread may use a shared reference to it. The pointer
// is dereferenced only in `Region::run`, while `scoped_region` holds the borrow.
unsafe impl Send for Erased {}
// SAFETY: as for `Send`: the pointee is `Sync` and `scoped_region` holds the borrow.
unsafe impl Sync for Erased {}

impl Erased {
    /// Erase the borrow of `body`. [`scoped_region`] is the one caller.
    #[expect(
        clippy::transmute_ptr_to_ptr,
        reason = "a pointer cast cannot widen the lifetime bound of a trait object"
    )]
    fn new(body: &Body<'_>) -> Self {
        let pointer: *const Body<'_> = body;
        let erased = {
            // SAFETY: the two pointer types differ only in the lifetime bound of the trait
            // object, so they have one layout and one vtable. No code relies on the longer
            // lifetime: `Region::run` states when it dereferences the pointer.
            unsafe { core::mem::transmute::<*const Body<'_>, *const Body<'static>>(pointer) }
        };
        Self(erased)
    }
}

struct State {
    /// Registered helpers currently inside the body.
    active: usize,
    /// The first panic a body raised.
    panic: Option<Payload>,
}

/// One chunk plan that its owner waits for and helpers join.
pub(crate) struct Region {
    next: AtomicUsize,
    total: usize,
    body: Erased,
    state: Mutex<State>,
    settled: Condvar,
}

impl Region {
    /// Take part in the plan as a helper, if chunks remain.
    ///
    /// A stale invitation, taken from a queue after the owner returned, finds the plan
    /// exhausted and does not touch the body.
    pub(crate) fn participate(&self) {
        {
            let mut state = lock(&self.state);
            if self.next.load(Ordering::Acquire) >= self.total {
                return;
            }
            state.active += 1;
        }
        // Deregisters on every exit, so the owner's wait for `active == 0` ends.
        let _registered = Registered(self);
        self.run();
    }

    /// Run the body once. Keep the first panic and cancel the unclaimed chunks after one.
    ///
    /// Private: the caller is the owner inside [`scoped_region`] or a registered helper.
    fn run(&self) {
        let claimer = Claimer::new(&self.next, self.total);
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the borrow behind the pointer is live. The owner calls this inside
            // `scoped_region`, which holds the borrow. A helper calls it between its
            // registration and its deregistration. `scoped_region` ends only after it saw
            // the plan exhausted and no helper registered, and the lock orders every later
            // registration after that, so a late helper is refused.
            let body = unsafe { &*self.body.0 };
            body(&claimer);
        }));
        if let Err(payload) = outcome {
            claimer.cancel();
            let surplus = {
                let mut state = lock(&self.state);
                if state.panic.is_none() {
                    state.panic = Some(payload);
                    None
                } else {
                    Some(payload)
                }
            };
            dispose(surplus);
        }
    }

    /// Wait until every chunk is claimed and no helper is inside the body.
    fn settle(&self) -> Option<Payload> {
        // A short plan is usually finished when the owner has done its share, and a sleep
        // and a wake cost more than the plan, so poll before waiting.
        for _ in 0..SETTLE_SPIN_ROUNDS {
            if self.next.load(Ordering::Acquire) >= self.total
                && let Ok(mut state) = self.state.try_lock()
                && state.active == 0
            {
                return state.panic.take();
            }
            core::hint::spin_loop();
        }
        let mut state = lock(&self.state);
        while self.next.load(Ordering::Acquire) < self.total || state.active != 0 {
            state = self
                .settled
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.panic.take()
    }
}

/// How many times the owner polls for a finished plan before it sleeps.
const SETTLE_SPIN_ROUNDS: u32 = 2048;

/// A helper registered in a [`Region`], deregistered on drop.
struct Registered<'a>(&'a Region);

impl Drop for Registered<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.0.state);
        state.active -= 1;
        if state.active == 0 {
            self.0.settled.notify_all();
        }
    }
}

/// Run `body` as a plan of `total` chunks and resume the first panic a thread raised in it.
///
/// `post` hands the region to helpers. With `owner_helps` the calling thread then takes
/// chunks too; without it, helpers must run them all. On return no thread uses `body`.
pub(crate) fn scoped_region(
    total: usize,
    body: &Body<'_>,
    owner_helps: bool,
    post: impl FnOnce(&Arc<Region>),
) {
    let region = Arc::new(Region {
        next: AtomicUsize::new(0),
        total,
        body: Erased::new(body),
        state: Mutex::new(State {
            active: 0,
            panic: None,
        }),
        settled: Condvar::new(),
    });
    let posted = catch_unwind(AssertUnwindSafe(|| post(&region)));
    if posted.is_err() {
        // Drop the chunks nobody claimed, so that the wait below ends.
        Claimer::new(&region.next, total).cancel();
    } else if owner_helps {
        region.run();
    }
    // Still inside the borrow of `body`: every path waits here before it ends.
    let raised = region.settle();
    if let Err(payload) = posted {
        dispose(raised);
        resume_unwind(payload);
    }
    if let Some(payload) = raised {
        resume_unwind(payload);
    }
}

/// The part of a forked job that does not depend on its types.
struct Signal {
    /// Set once, by the last access of the runner to the frame.
    done: AtomicBool,
    /// The owner's thread, woken when `done` is set.
    waiter: Thread,
}

/// A closure and its result slot, in the frame of [`fork`].
struct Frame<F, R> {
    func: Mutex<Option<F>>,
    result: Mutex<Option<std::thread::Result<R>>>,
    signal: Signal,
}

impl<F: FnOnce() -> R + Send, R: Send> Frame<F, R> {
    /// Run the closure, if it has not run, and keep what it returned or raised.
    fn run(&self) {
        let func = lock(&self.func).take();
        if let Some(func) = func {
            let outcome = catch_unwind(AssertUnwindSafe(func));
            *lock(&self.result) = Some(outcome);
        }
    }

    /// [`Self::run`] behind an erased pointer, as [`JobRef::run`] calls it.
    ///
    /// # Safety
    /// `data` points to a live `Self`.
    unsafe fn run_erased(data: *const ()) {
        // SAFETY: the caller guarantees that `data` points to a live `Self`.
        let frame = unsafe { &*data.cast::<Self>() };
        frame.run();
    }
}

/// The one right to run a forked closure. It cannot be copied. Running or dropping it tells
/// the owner that no other thread will touch the frame.
pub(crate) struct JobRef {
    data: *const (),
    signal: *const Signal,
    // SAFETY: only `job_ref` fills this field, with the function for the type of `data`.
    run: unsafe fn(*const ()),
}

// SAFETY: the frame behind the pointers holds a closure and a result that are `Send`, and it
// is shared only through its mutexes, its flag and a thread handle, which are `Sync`.
unsafe impl Send for JobRef {}

/// Names a job without a right to run it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct JobId(usize);

impl JobRef {
    /// The name of this job. Two live jobs have different names.
    pub(crate) fn id(&self) -> JobId {
        JobId(self.data.addr())
    }

    /// Run the job. Its owner is told when the reference drops at the end.
    pub(crate) fn run(self) {
        // SAFETY: `job_ref` made both fields from one frame, and that frame lives until this
        // reference is used up, which happens when `self` drops below.
        unsafe { (self.run)(self.data) }
    }

    /// Give up the reference without a signal. Only [`fork`] calls it, on its own job.
    #[expect(
        clippy::mem_forget,
        reason = "the owner holds the reference, so it needs no signal to itself"
    )]
    fn reclaim(self) {
        core::mem::forget(self);
    }
}

impl Drop for JobRef {
    fn drop(&mut self) {
        // SAFETY: the frame lives until `done` is set, and only this drop sets it.
        let signal = unsafe { &*self.signal };
        // Cloned first: the frame may be gone as soon as the flag is set.
        let waiter = signal.waiter.clone();
        signal.done.store(true, Ordering::Release);
        waiter.unpark();
    }
}

/// How many times the owner polls for a finished job before it parks.
const FORK_SPIN_ROUNDS: u32 = 8192;

/// Keeps the frame of [`fork`] alive until the reference to it is used up.
struct Hold<'a> {
    signal: &'a Signal,
    released: bool,
}

impl Hold<'_> {
    /// Wait until the reference is used up. `help` runs other work and tells whether it did.
    fn wait(&mut self, mut help: impl FnMut() -> bool) {
        let mut idle_rounds = 0;
        while !self.released {
            if self.signal.done.load(Ordering::Acquire) {
                self.released = true;
            } else if help() {
                idle_rounds = 0;
            } else if idle_rounds < FORK_SPIN_ROUNDS {
                // The runner is usually about to finish, and parking costs more.
                idle_rounds += 1;
                core::hint::spin_loop();
            } else {
                // A stale wake of an earlier job only makes the loop read the flag again.
                std::thread::park();
            }
        }
    }
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        self.wait(|| false);
    }
}

/// Run `a` here while another thread may run `b`, and return what each returned or raised.
///
/// `push` queues the job. After `a`, `take` removes the named job from the queue if it is
/// still there, and `b` then runs here. Otherwise this thread calls `help` until the job is
/// done.
pub(crate) fn fork<RA, RB: Send>(
    a: impl FnOnce() -> RA,
    b: impl FnOnce() -> RB + Send,
    push: impl FnOnce(JobRef),
    take: impl FnOnce(JobId) -> Option<JobRef>,
    help: impl FnMut() -> bool,
) -> (std::thread::Result<RA>, std::thread::Result<RB>) {
    let frame = Frame {
        func: Mutex::new(Some(b)),
        result: Mutex::new(None),
        signal: Signal {
            done: AtomicBool::new(false),
            waiter: std::thread::current(),
        },
    };
    let left = {
        // Declared after the frame, so it drops first: neither a return nor an unwind out
        // of a closure below ends the frame while the reference exists.
        let mut hold = Hold {
            signal: &frame.signal,
            released: false,
        };
        let job = job_ref(&frame);
        let id = job.id();
        push(job);
        let left = catch_unwind(AssertUnwindSafe(a));
        match take(id) {
            Some(job) if job.id() == id => {
                job.reclaim();
                hold.released = true;
            }
            Some(other) => other.run(),
            None => {}
        }
        hold.wait(help);
        left
    };
    // The reference is used up. If nobody ran the closure, it runs here.
    frame.run();
    let right = frame
        .result
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    #[expect(
        clippy::expect_used,
        reason = "`Frame::run` stores a result whenever it takes the closure"
    )]
    let right = right.expect("INVARIANT: the closure ran here or on the thread waited for");
    (left, right)
}

/// The one reference to the job in `frame`. [`fork`] calls it once for each frame.
fn job_ref<F: FnOnce() -> R + Send, R: Send>(frame: &Frame<F, R>) -> JobRef {
    JobRef {
        data: core::ptr::from_ref(frame).cast(),
        signal: core::ptr::from_ref(&frame.signal),
        run: Frame::<F, R>::run_erased,
    }
}

#[cfg(test)]
mod tests {
    use super::{JobRef, fork, scoped_region};
    use crate::slot::lock;
    use core::cell::Cell;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    /// The owner sees a job that finishes before it waits, and one that finishes after it
    /// has parked. A lost wake would hang the test.
    #[test]
    fn a_wake_before_or_after_the_owner_parks_is_not_lost() {
        for (owner, runner) in [(50, 0), (0, 200)] {
            let (send, receive) = mpsc::channel::<JobRef>();
            std::thread::scope(|scope| {
                scope.spawn(move || {
                    let job = receive.recv();
                    std::thread::sleep(Duration::from_millis(runner));
                    if let Ok(job) = job {
                        job.run();
                    }
                });
                let (left, right) = fork(
                    || std::thread::sleep(Duration::from_millis(owner)),
                    || 7_u32,
                    |job| drop(send.send(job)),
                    |_| None,
                    || false,
                );
                assert!(left.is_ok());
                assert!(matches!(right, Ok(7)));
            });
        }
    }

    /// A queue that drops the job, hands it back or panics leaves a finished frame.
    #[test]
    fn a_job_that_no_other_thread_runs_still_runs_here() {
        let (_, right) = fork(|| (), || 1_u32, drop, |_| None, || false);
        assert!(matches!(right, Ok(1)));

        let queue = Cell::new(None);
        let (_, right) = fork(
            || (),
            || 2_u32,
            |job| queue.set(Some(job)),
            |_| queue.take(),
            || false,
        );
        assert!(matches!(right, Ok(2)));

        let raised = catch_unwind(AssertUnwindSafe(|| {
            fork(
                || (),
                || 3_u32,
                |job| {
                    drop(job);
                    std::panic::resume_unwind(Box::new("push"))
                },
                |_| None,
                || false,
            )
        }));
        assert!(raised.is_err());
    }

    /// An invitation used after its plan returned does not touch the body.
    #[test]
    fn a_stale_invitation_does_nothing() {
        let mut kept = None;
        let ran = Mutex::new(0);
        scoped_region(
            1,
            &|claimer| {
                while claimer.claim().is_some() {
                    *lock(&ran) += 1;
                }
            },
            true,
            |region| kept = Some(Arc::clone(region)),
        );
        assert!(kept.is_some());
        if let Some(region) = kept {
            region.participate();
        }
        assert_eq!(*lock(&ran), 1);
    }
}
