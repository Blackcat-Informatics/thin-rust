<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Performance baselines

Measure one public operation in a real caller. Keep measurements out of
the correctness gates. A performance claim names the implementation,
input, machine, compiler, profile and comparison.

## Run a benchmark

Put the dependency-free executable under
`crates/<directory>/benches/<crate>-baseline.rs`. Declare its name in
`[[bench]]` with `harness = false`. Run it with the package name in
`CRATE` from the repository root.

```sh
make bench CRATE="$CRATE"
```

Use a release build, a monotonic clock, inputs prepared before timing and
`std::hint::black_box` on inputs and results. Verify the result outside
the timed region. Warm up first and choose a batch large enough to measure
above clock noise. Repeat independent batches. Keep individual measurements
and report the median and spread. Never fail a correctness test on elapsed
time. Mark an unavailable measurement explicitly.

## Record one comparison

Use the same machine, target, profile, input and calling operation for
both versions. Record each revision and lockfile, `rustc -vV`, Cargo
version, processor, memory, operating system, target features, worker
count and build flags. Keep third-party programs outside the implementation
checkout. Give verification only the public workload and expected result.

| Question | Measurement |
| --- | --- |
| How much work finishes? | Record completed operations, input bytes and elapsed nanoseconds per batch. Divide work by elapsed seconds for operations or bytes per second. Report latency per operation separately. |
| What gets allocated? | Profile the same batch separately. Count allocations, reallocations and bytes requested, peak live bytes and retained bytes. Exclude fixture setup and include output ownership. Name the profiler and its scope. |
| What reaches the caller? | Compare a minimal executable with and without the operation. Keep stripping, linking, LTO and panic strategy fixed. Record artifact bytes, package bytes and the resolved normal and build dependency graph. |
| What does compilation cost? | Measure wall time for a fresh build and a rebuild after the same small caller edit. Use an isolated output directory, prefetch inputs, hold job count fixed and record cache and incremental settings. Report scheduling delays separately. |

For a managed cold build, use `STAGE_CARGO_SEED=off` only for the
measurement. Never clear a shared cache. Measure native code and Wasm
separately, identifying the Wasm host and excluding its startup cost
from steady-state throughput.

## Initial workloads

- For [errors](contracts/error.md), compare a complete borrowed visit,
  early stop and cause inspection. Use a visitor that allocates nothing
  and verify the inspection path independently of string rendering.
- For [arguments](contracts/args.md), measure the smallest invocation,
  repeated tags, long paths, a late invalid choice and help rendering
  separately. Keep process startup, terminal output and command execution
  out of parsing time.

Retain the workload definition, raw observations and explanation of
trade-offs with the comparison. Record a baseline on the first working
implementation. Unmeasured operations have no performance claim.
