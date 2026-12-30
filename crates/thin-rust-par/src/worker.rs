// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Which pool the current thread works for.

use core::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use crate::scoped::Scoped;
#[cfg(not(target_family = "wasm"))]
use crate::standing::Standing;

/// A closure that every worker runs once, first, on its own thread.
pub(crate) type StartHandler = Arc<dyn Fn(usize) + Send + Sync>;

/// The threads of a pool, in one of its two forms.
#[derive(Clone)]
pub(crate) enum Crew {
    /// Threads that live as long as the pool.
    #[cfg(not(target_family = "wasm"))]
    Standing(Arc<Standing>),
    /// Threads started for each piece of work, or none on a target without threads.
    Scoped(Arc<Scoped>),
}

impl Crew {
    pub(crate) fn threads(&self) -> usize {
        match self {
            #[cfg(not(target_family = "wasm"))]
            Self::Standing(crew) => crew.threads(),
            Self::Scoped(crew) => crew.threads(),
        }
    }

    /// Whether both are the crew of one pool.
    pub(crate) fn is(&self, other: &Self) -> bool {
        match (self, other) {
            #[cfg(not(target_family = "wasm"))]
            (Self::Standing(one), Self::Standing(two)) => Arc::ptr_eq(one, two),
            (Self::Scoped(one), Self::Scoped(two)) => Arc::ptr_eq(one, two),
            #[cfg(not(target_family = "wasm"))]
            _ => false,
        }
    }
}

std::thread_local! {
    static WORKER: RefCell<Option<(Crew, usize)>> = const { RefCell::new(None) };
}

/// The crew the current thread belongs to and its index there.
pub(crate) fn current() -> Option<(Crew, usize)> {
    WORKER.with_borrow(Clone::clone)
}

/// The number of threads of the current crew.
pub(crate) fn current_threads() -> Option<usize> {
    WORKER.with_borrow(|worker| worker.as_ref().map(|(crew, _)| crew.threads()))
}

/// The index of the current thread in its crew.
pub(crate) fn current_index() -> Option<usize> {
    WORKER.with_borrow(|worker| worker.as_ref().map(|&(_, index)| index))
}

/// Restores what the thread was before.
struct Restore(Option<(Crew, usize)>);

impl Drop for Restore {
    fn drop(&mut self) {
        let ended = WORKER.replace(self.0.take());
        drop(ended);
    }
}

/// Run `f` as the worker `index` of `crew`.
pub(crate) fn enter<R>(crew: Crew, index: usize, f: impl FnOnce() -> R) -> R {
    let _restore = Restore(WORKER.replace(Some((crew, index))));
    f()
}

/// Run the start handler on a new worker.
///
/// A worker without its state would give wrong results or leave work waiting, so a handler
/// that panics stops the process.
pub(crate) fn start(handler: Option<&StartHandler>, index: usize) {
    if let Some(handler) = handler
        && catch_unwind(AssertUnwindSafe(|| handler(index))).is_err()
    {
        std::process::abort();
    }
}
