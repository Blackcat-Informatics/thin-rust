// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The ways a pool is refused.

use core::fmt;

/// Why a pool could not be built or could not run work.
#[derive(Debug)]
#[non_exhaustive]
pub enum PoolError {
    /// A pool of no threads was requested. A pool has at least one thread; to run
    /// without workers, request one.
    ZeroThreads,
    /// The operating system refused to start a worker thread.
    Spawn(std::io::Error),
    /// The tables for the requested number of workers cannot be allocated, so no thread was
    /// started. A pool of a sane size never meets this.
    Allocation(std::collections::TryReserveError),
    /// [`Pool::install`](crate::Pool::install) was called on a worker of a different
    /// pool. The worker would block on the other pool while that pool's work could
    /// need this one, so the call is refused; install from outside either pool.
    NestedInstall,
    /// [`broadcast`](crate::broadcast) was called from inside a chunk of a plan or the
    /// second closure of a `join`, on any thread and any pool size. Every worker must take
    /// part in a broadcast, and the thread waiting for that work cannot; broadcast from
    /// outside the plan.
    BroadcastInsidePlan,
    /// [`broadcast`](crate::broadcast) on a [`scoped`](crate::PoolBuilder::scoped) pool
    /// needs every worker of the pool, and some of them are running other work, so the
    /// call returns at once. No callback has run. Call it again when that work has ended.
    BroadcastWorkersBusy,
}

impl thin_rust_error::StructuredError for PoolError {
    thin_rust_error::error_visit! {
        ZeroThreads => "par-zero-threads" {},
        Spawn(cause) => "par-spawn" { "cause" => Cause(cause) },
        Allocation(cause) => "par-allocation" { "cause" => Cause(cause) },
        NestedInstall => "par-nested-install" {},
        BroadcastInsidePlan => "par-broadcast-inside-plan" {},
        BroadcastWorkersBusy => "par-broadcast-workers-busy" {},
    }
}

impl fmt::Display for PoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroThreads => {
                f.write_str("a pool of zero threads was requested; request at least one thread")
            }
            Self::Spawn(error) => write!(f, "could not start a worker thread: {error}"),
            Self::Allocation(error) => write!(
                f,
                "could not allocate the tables for the requested number of workers: {error}"
            ),
            Self::NestedInstall => f.write_str(
                "install was called on a worker of a different pool; call it from a thread \
                 outside both pools",
            ),
            Self::BroadcastInsidePlan => f.write_str(
                "broadcast was called from inside a plan or a join; call it from a thread \
                 that is not running work another thread waits for",
            ),
            Self::BroadcastWorkersBusy => f.write_str(
                "broadcast needs every worker of a scoped pool, and some are running other \
                 work; nothing ran, so call it again when that work has ended",
            ),
        }
    }
}

impl std::error::Error for PoolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spawn(error) => Some(error),
            Self::Allocation(error) => Some(error),
            Self::ZeroThreads
            | Self::NestedInstall
            | Self::BroadcastInsidePlan
            | Self::BroadcastWorkersBusy => None,
        }
    }
}
