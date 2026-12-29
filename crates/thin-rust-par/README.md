<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-par

Parallel work over borrowed data, on a pool of threads that the caller
creates, sizes and owns. Each call returns the value that a plain loop
computes, in the order of the input. The crate depends on `thin-rust-error`
alone, reads no environment variable and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-par = "0.1"
```

## Example

```rust
use thin_rust_par::{Pool, join, map};

let pool = Pool::new(4)?;
let words = ["one", "three", "five"];

// Work borrows from the caller and ends before the call returns.
let (lengths, longest) = pool.install(|| {
    join(
        || map(&words, |word| word.len()),
        || words.iter().max_by_key(|word| word.len()),
    )
})?;
assert_eq!(lengths, [3, 5, 4]);
assert_eq!(longest, Some(&"three"));
# Ok::<(), thin_rust_par::PoolError>(())
```

## Create and enter a pool

The crate has no global pool and starts no thread by itself. Outside every
pool, each operation runs in order on the calling thread. A program that
never calls `Pool::install` or `Pool::broadcast` therefore gets correct results
and no parallel work.

| Pool | Threads | Use it |
| --- | --- | --- |
| `Pool::new(n)` | `n` threads that stand until the pool is dropped | For repeated or short work |
| `Pool::builder(n).scoped().build()` | Threads started for each piece of work, in safe code alone | For rare, long work, or to compare the two |

Both give the same results, except that a scoped broadcast can be refused. A pool
of zero threads is refused. Dropping a pool stops its threads and waits for them.

## Items

| Job | Items |
| --- | --- |
| Map items, in order | `map`, `map_init`, `map_mut` |
| Map chunks, in order | `map_chunks`, `map_chunks_init`, `try_map_chunks`, `try_map_chunks_footprint` |
| Visit items or indexes | `for_each`, `for_each_index`, `for_each_until` |
| Run two closures | `join` |
| Sort in place | `sort_unstable_by` |
| Run once on every worker | `broadcast`, `Pool::broadcast` |
| Choose a chunk length | `chunk_len_for_threads`, `current_num_threads` |

`map_init` and `map_chunks_init` give each thread a state of its own, such as
a scratch buffer. `try_map_chunks` returns a refused allocation as an error.

## What stays the same

- The result does not depend on the number of threads, the form of the pool
  or the target, if the callbacks do not observe the worker, the pool size or
  a state shared between chunks. The state of `map_init` and
  `map_chunks_init` is such a state: a value must not show what earlier items
  left in it. The comparison given to `sort_unstable_by`
  must be a total order.
- `broadcast` returns one value for each worker, so its result follows the
  size of the pool. `for_each_until` may run items after the one that breaks.
- A worker that starts a plan takes part in it and waits only for chunks that
  another thread already runs. Nested plans cannot deadlock.
- A panic in a chunk cancels the chunks that no thread has claimed. It
  resumes with its payload on the thread that started the plan, after the
  running chunks have finished. `join` runs both closures and resumes the
  panic of the first one.
- If a destructor panics while the crate discards results after a panic, the
  first panic is the one that resumes. The payload of the second is leaked,
  because dropping it could panic again.

## Refusals

| `PoolError` | Cause |
| --- | --- |
| `ZeroThreads` | A pool of no threads |
| `Spawn` | The system refused a thread |
| `Allocation` | The tables for the workers could not be allocated |
| `NestedInstall` | `install` on a worker of a different pool |
| `BroadcastInsidePlan` | `broadcast` where the thread that waits cannot take part |
| `BroadcastWorkersBusy` | `broadcast` on a scoped pool while one of its workers is in use |

When the system refuses a helper to a scoped pool inside a plan or a `join`,
the work runs on the threads that exist. A `broadcast` returns `Spawn` in that
case, and its closure may already have run on some workers.

A `broadcast` on a scoped pool returns `BroadcastWorkersBusy` at once, before
its closure runs anywhere. Call it again when the other work has ended. On a
standing pool it waits for the worker instead.

## WebAssembly

A pool has one worker there, the calling thread, and runs everything in
order. A start handler does not run. A panic ends the program under the
target's default `panic = "abort"`, so nothing is resumed.

## Unsafe code

One private module, `src/kernel.rs`, contains all of the unsafe code. It lets
a standing thread run a closure that borrows from the frame of its caller,
and each block has its proof beside it. The scoped pool does the same work
without it, and one set of tests runs on both. A build for WebAssembly
contains no unsafe code. [OPTIMIZATIONS](OPTIMIZATIONS.md) gives the gain and
the cases where there is none.
