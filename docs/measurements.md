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

## Choosing between public calls

These are measurements of the native callers in the crate benchmarks.
Run `make bench CRATE=thin-rust-xxh64`, for example, to repeat the prefix
comparison. Use the [crate index](capabilities.md) to find the other
package names and their storage costs.

Each row gives the median for the whole operation across 25 samples.
The first table gives the observed range. The second gives the median
absolute deviation. The host ran other workloads during the measurements.
Small differences within the spread give little reason to change a caller.

| Work | First form | Second form |
| --- | --- | --- |
| `thin-rust-xxh64`, 16 names of 104 bytes with a 96-byte prefix | Whole names 127 ns (123 to 182) | Reused prefix 147 ns (140 to 251) |
| SHA-256, 16 inputs from zero to 512 bytes, 2,331 bytes in all | Individual digests 1,967 ns (1,766 to 2,638) | `digest_many` 1,968 ns (1,774 to 2,314) |
| SHA3-256, 136 bytes | Whole input 865 ns (791 to 1,012) | `finalize_reset` 828 ns (713 to 1,271) |
| `Shake256`, 3,072 output bytes | One byte per call 24.17 µs (20.44 to 28.30) | Eight bytes per call 10.62 µs (9.58 to 17.12) |

| Work | First form | Second form |
| --- | --- | --- |
| BLAKE3, 3 MiB plus 37 bytes | Serial 522.5 µs ± 23.1 | One additional scoped worker 368.1 µs ± 15.6 |
| SHA-1, eight legacy inputs from zero to 1,024 bytes | Individual digests 1.049 µs ± 0.065 | `digest_many_into` 1.090 µs ± 0.079 |
| Look up 1,024 trusted triples of `u32` | `RandomState` 10.65 µs ± 1.77 | `FixedState` 3.887 µs ± 0.020 |
| HMAC-SHA-256, 256 bytes | New key setup 458 ns ± 6 | Reused key 395 ns ± 15 |
| Ed25519 strict verification, 64 bytes | Parsed public key 33.88 µs ± 0.16 | Prepared key 41.87 µs ± 2.07 |

The BLAKE3 case includes thread creation and joining. Set the worker
threshold to match the host and the size distribution of the input.
For `thin-rust-xxh64` the suffix path avoids materializing names. When the names
already exist, this sample favors hashing them directly. Preparation
alone gave no speed gain for the Ed25519 sample. Retain the strict
verification contract with either key representation.

The release build used Rust 1.103.0-nightly (`47a8f579a`), Cargo
1.103.0-nightly (`27b02cce6`), thin LTO, one code generation unit and
the native CPU target on x86-64 Linux 7.3.8. The Ryzen AI Max+ 395
host had 93 GiB of RAM. Each caller used one thread except for the
explicit worker case. The WebAssembly examples check results. These
times apply only to the native build.

### Inlining the vector helpers

The same host ran the hex and SHA-2 benchmarks with ordinary inlining
and with forced inlining on the helpers that specify target features.
The linked hex benchmarks each contained 2,835 call instructions.
The SHA-2 pair each contained 3,025. Instruction order differed. The
counts describe the executables and do not establish which calls ran.

| Operation | Ordinary inlining, median ns (range) | Forced inlining, median ns (range) |
| --- | ---: | ---: |
| AVX2 hex encoding, 32 bytes | 6.12 (4.75 to 9.95) | 4.70 (3.60 to 8.17) |
| AVX2 hex encoding, 256 bytes | 10.13 (7.33 to 14.86) | 13.20 (6.15 to 31.91) |
| SHA-256 digest, 32 bytes | 65.6 (64.3 to 67.0) | 65.7 (65.3 to 66.1) |
| SHA-256 digest, 256 bytes | 210.7 (195.6 to 220.1) | 217.3 (216.0 to 222.0) |

At 1 MiB the second build also ran faster on both workloads. The builds
ran in sequence under varying host load. The results give no consistent
benefit across sizes, so the helpers retain ordinary inlining.

## Large JSON file

To check whether input and output offsets cross 4 GiB while buffers
remain bounded, announce the run and use a 64-bit host. From the repository
root run `python3 -B tools/json_stream.py .stage` with an existing scratch
directory. Allow 5 GiB of free space and about a minute on a local SSD.
The command removes its temporary file and caller. Use `--bytes` to
set the minimum file size. The default leaves room for compact output
to cross the same boundary after escape decoding.

The caller generates one array of versioned records with repeated names,
nested arrays, UTF-8, surrogate pairs, a long ASCII value and an exponent.
It reads chunks of 65,521 bytes, checks decoded values and number spellings
and drains compact output after each chunk. It checks both byte counts
and reports retained buffer capacity. This measures one input shape.
A larger split token, deeper nesting or sorted output can use more memory.
