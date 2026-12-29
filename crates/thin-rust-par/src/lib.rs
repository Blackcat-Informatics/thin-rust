// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Structured parallelism on a pool that the caller owns.
//!
//! Work borrows from the caller's frame and ends before the call returns. Each plan
//! operation, [`join`] and the sort returns the value that one thread computes in a loop,
//! whatever the number of threads, if the value of each callback depends only on its input.
//! A callback that observes the worker, the pool or what an earlier call left in the state
//! of [`map_init`] or [`map_chunks_init`] gives a result that follows the scheduling.
//!
//! ```
//! let pool = thin_rust_par::Pool::new(4)?;
//! let words = ["one", "three", "five"];
//! let lengths = pool.install(|| thin_rust_par::map(&words, |word| word.len()))?;
//! assert_eq!(lengths, [3, 5, 4]);
//! # Ok::<(), thin_rust_par::PoolError>(())
//! ```
//!
//! # The model
//!
//! * A [`Pool`] has the number of threads its caller states. [`Pool::install`] runs a
//!   closure on a worker, and all work that the closure starts runs on that pool. The crate
//!   has no global pool and starts no thread by itself: outside every pool, work runs in
//!   order on the calling thread.
//! * A *chunk plan* splits an input into chunks by its length and a chunk length
//!   ([`chunk_len_for_threads`] is the usual choice). Threads claim chunk indexes from one
//!   counter and write each result into the slot of its chunk. The caller reads the slots in
//!   order.
//! * A worker that starts a plan takes part in it, and waits only for chunks that another
//!   thread already runs. Nested plans therefore cannot deadlock.
//! * A panic in a chunk cancels the chunks not yet claimed. It is resumed with its payload
//!   on the thread that started the plan, after the running chunks have finished. Under
//!   `panic = "abort"` a panic ends the process.
//!
//! # Two forms of a pool
//!
//! [`Pool::new`] keeps standing threads. A plan starts quickly, and state in a thread-local
//! survives from one plan to the next. One kernel module holds the unsafe code this needs.
//! [`PoolBuilder::scoped`] gives a pool that starts threads for each piece of work, in safe
//! code alone. Both give the same results.
//!
//! # WebAssembly
//!
//! Either pool has one worker, the calling thread, and runs all work there in order. The
//! build holds no unsafe code. A start handler does not run.

#![deny(unsafe_code)]

mod busy;
mod claim;
mod error;
mod in_place;
#[cfg(not(target_family = "wasm"))]
#[cfg_attr(
    not(target_family = "wasm"),
    expect(
        unsafe_code,
        reason = "a standing worker runs a closure that borrows from the frame of its caller"
    )
)]
mod kernel;
mod ops;
mod plan;
mod pool;
mod scoped;
mod slot;
mod sort;
#[cfg(not(target_family = "wasm"))]
mod standing;
mod worker;

pub use error::PoolError;
pub use ops::{
    for_each, for_each_index, for_each_until, map, map_chunks, map_chunks_init, map_init, map_mut,
    try_map_chunks, try_map_chunks_footprint,
};
pub use plan::chunk_len_for_threads;
pub use pool::{Pool, PoolBuilder, broadcast, current_num_threads, current_thread_index, join};
pub use sort::sort_unstable_by;

use pool::run_region;

/// Compiles the example of the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
