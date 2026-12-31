<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-alloc-probe`

This crate measures the allocation behavior of other code. It does not
speed up or shrink anything itself. See the [README](README.md). Use it to
prove a throughput or memory change.

## Resources

Count allocations and resizes across joined workers with
`try_measure_process`. A busy ledger refuses the closure. Format the totals
outside the window.

## Automatic

An idle thread checks its window flag and skips the counter updates.
A process window admits each successful resize once. It records the
low point after removing the old layout and the high point after adding
the new one. An unrelated thread window can stay open at the same time.

Nothing runs unless a binary registers the allocator. Kept as a
development dependency, the crate adds nothing to a production build.

## Opt-in

- Register `CountingAllocator` once per binary with `#[global_allocator]`.
- `CurrentThreadWindow::open`, `sample` and `close` count the opening
  thread only. Use it in `cargo test`, where tests run concurrently.
- `WholeProcessWindow::open`, `sample`, `close` and `metered` count every
  thread. Use it for work that fans out. One may be open at a time, and
  opening a second panics.
- `try_open` reports a conflict without panicking. `close_detailed` also
  reports fresh allocations and resizes separately.
- `measure_process` returns the value and raw totals. `whole_process_report`
  formats the totals after closing the window.
- `measure_repeat` measures the second of two runs on the calling thread.
- `try_resident_kib` takes the page size in bytes and checks the conversion.
- `resident_kib` reads `/proc/self/statm` on Linux and returns zero elsewhere.

## Maximum throughput

Compare the allocation count of two designs over the same input. Fewer
allocations mean less allocator traffic. Measure after a warm-up call so
that lazily built state does not count.

## Minimum memory

Read the four quantities separately: count, requested bytes, retained
bytes and peak working bytes. Use the peak to size a memory budget and the
retained figure to size a stored result.

## Comparison

On one thread of an AMD Ryzen AI Max+ 395 on x86-64 Linux, a caller built
with Rust `1.103.0-nightly` (`47a8f579a`, optimization level 3) measures
the enclosing thread with `CountingAllocator` over `System`. A process
window around a constant result in 0.1.1 costs zero allocation calls with
`measure_process`. Keeping the formatted string from `whole_process_report`
costs four calls, 180 requested bytes and 96 retained bytes on both 0.1.0
and 0.1.1. Formatting costs depend on the text.

A second caller creates a 16-byte vector, reserves another 16 bytes
exactly and drops it, 50,000 times. With thread recording, process
recording or both, each active window reports 100,000 calls, 2,400,000
requested bytes, zero retained bytes and a 32-byte span in both versions.
Elapsed times vary under concurrent load. No speed ratio is established.

## Trade-offs

A per-thread window misses worker threads, and a whole-process window
absorbs the traffic of unrelated threads. Neither reports an error, so
choose by what the measured code does. Retained and peak bytes are
allocator layout sizes, not resident memory. A buffer moved across threads
changes the meaning of a per-thread retained delta.
