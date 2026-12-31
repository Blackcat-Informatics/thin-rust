<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-alloc-probe

A counting allocator and the two measurement windows that read it. Use it
in tests, benchmarks and examples to prove a claim such as "this operation
allocates nothing" or "this phase peaks below a budget".

The crate has no dependency. It is a development tool: keep it under
`[dev-dependencies]`, so that it adds nothing to a production build. It
builds for `wasm32-unknown-unknown`. Its unsafe code is the `GlobalAlloc`
implementation alone, where each method forwards its exact arguments to the
system allocator. A thin-rust crate has unsafe code only where the policy
check of the repository names it: in the kernel module of a shipped crate, or
in a development tool such as this one.

```toml
[dev-dependencies]
thin-rust-alloc-probe = "0.1"
```

## Using it

A binary declares `#[global_allocator]` once. The registration stays at the
use site. The crate supplies the type and the windows.

```rust,ignore
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

let window = CurrentThreadWindow::open();
do_the_thing();
let measured = window.close();
assert_eq!(measured.allocations, 0);
```

## Two windows for two measurements

| Window | Counts | Use it for | Failure of the other one |
| --- | --- | --- | --- |
| `CurrentThreadWindow` | The opening thread only | `cargo test`, where one binary runs its tests concurrently over one allocator | A whole-process window absorbs the traffic of a sibling test, so the same assertion passes or fails by scheduling |
| `WholeProcessWindow` | Every thread | Code that fans out over worker threads | A per-thread window misses the workers and reports a parallel phase as nearly free |

Neither is a default. The wrong one returns a plausible number that means
nothing, so the names say what each measures.

## Four quantities, never blended

`Measurement` reports allocation count, requested bytes, retained bytes and
peak working bytes separately. Requested bytes are allocator traffic,
including memory freed again inside the window. Retained bytes are the signed change in
live bytes, including frees of earlier allocations. Peak working bytes span the lowest and highest
live-byte levels, including the opening level. A phase that allocates and frees one large buffer
repeatedly has high traffic and a modest peak. A phase that assembles one
large structure has the reverse.

Retained and peak bytes are allocator layout sizes, not resident memory.
A per-thread window counts calls on its opening thread, so a buffer moved
to another thread changes the meaning of its retained delta. Use a
whole-process window when allocation and release cross threads, and isolate
it from unrelated concurrent work.

`peak_report` renders one report line and returns it. The caller decides
where it goes. `resident_kib` reads the resident set size on Linux and
returns zero elsewhere.

Use `try_open` on either window to handle a conflict as `WindowBusy`.
A failed attempt leaves the active window in place. Use `sample_detailed`
or `close_detailed` to separate fresh allocations from successful resizes.
The process window drains admitted operations at close. A live sample can
observe concurrent work in progress.

`measure_repeat` runs a closure twice on the calling thread and measures the
second run, so storage that the closure keeps is ready. It panics if the two
results differ. `DetailedMeasurement` displays as one line of counts. Both are
new in version 0.1.4.

`try_measure_process` returns the result and a `DetailedMeasurement`.
A busy process window returns `WindowBusy` before the closure runs.
`measure_process` returns the result and a `Measurement`. Use
`whole_process_report` for a formatted string. On Linux, pass the host page
size in bytes to `try_resident_kib` to handle large pages and read errors.
The convenience function `resident_kib` assumes 4 KiB pages.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0`. The three complete license texts
accompany the crate.
