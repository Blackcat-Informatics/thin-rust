<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-alloc-probe`

This crate measures the allocation behavior of other code. It does not
speed up or shrink anything itself. See the [README](README.md). Use it to
prove a throughput or memory change.

## Automatic

Nothing runs unless a binary registers the allocator. Kept as a
development dependency, the crate adds nothing to a production build.

## Opt-in

- Register `CountingAllocator` once per binary with `#[global_allocator]`.
- `CurrentThreadWindow::open`, `sample` and `close` count the opening
  thread only. Use it in `cargo test`, where tests run concurrently.
- `WholeProcessWindow::open`, `sample`, `close` and `metered` count every
  thread. Use it for work that fans out. One may be open at a time, and
  opening a second panics.
- `whole_process_report` returns the value and the rendered `Measurement`.
- `resident_kib` reads `/proc/self/statm` on Linux and returns zero elsewhere.

## Maximum throughput

Compare the allocation count of two designs over the same input. Fewer
allocations mean less allocator traffic. Measure after a warm-up call so
that lazily built state does not count.

## Minimum memory

Read the four quantities separately: count, requested bytes, retained
bytes and peak working bytes. Use the peak to size a memory budget and the
retained figure to size a stored result.

## Trade-offs

A per-thread window misses worker threads, and a whole-process window
absorbs the traffic of unrelated threads. Neither reports an error, so
choose by what the measured code does. Retained and peak bytes are
allocator layout sizes, not resident memory. A buffer moved across threads
changes the meaning of a per-thread retained delta.
