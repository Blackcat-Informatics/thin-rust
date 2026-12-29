<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-testkit`

The time of a suite is mostly the time of the code under test. The crate keeps
its own part small and spends freely on a failure. See the [README](README.md)
for the modules.

## Resources

Compare every two-part split with `check_splits`. Use short fixtures because
replaying the whole input at each split costs quadratic time. Compare
resident snapshots without allocation. Reuse input with `Runner::run_text`
and `run_bytes`.

## Automatic

- Matching resident snapshots compare bytes directly. File checks stream
  into a comparator. Differences use three context lines and an 8 KiB
  diagnostic budget by default. The line diff searches up to 48 edits
  before showing a local excerpt. Binary output uses hexadecimal windows.
- Serial cases share an output buffer. Success names survive only with
  `--show-output`. Sorted unique names need no index for validation.
  `Trial::static_test` takes a borrowed name and a function pointer.

- `harness` runs cases on as many threads as the machine offers. A program with
  one case, or with one that a filter leaves, starts none.
- The property runner reuses the draw record between cases. Each draw
  contributes zero to eight bytes to a replay, according to its bound.
  Shrinking runs only after a failure.
- `vectors::Recorder` checks a whole row before appending it. It keeps the
  encoded fields and discards no decoded copies. The readers check the
  digest in fixed space, allocating diagnostic strings only on failure.
- `text::hex_dump` sizes its buffer for the actual offset widths, including
  the extra digits from offset `0x10000` onward.
- The benchmark reader borrows JSON keys and number spellings. The two
  report schemas need at most two open containers. Fixed arrays track
  repeated keys. Count validation reuses the raw totals and context.
- `bench::Estimates` computes the median and outlier fences on one sorted
  copy, then reuses it for absolute deviations. Bootstrap sampling still
  reads the original order.
- `bench` takes the seed of its bootstrap from the name of the benchmark, so the
  same samples give the same interval.

## Opt-in

- Choose `check_splits_at` or `check_chunks` for large fixtures.
  Keep exhaustive checks on small fixtures.
- Use `with_retained_draw_bytes` to keep a larger replay buffer across
  cases. A high limit trades live capacity for fewer resizes.
- Supply capacity once to `Estimates::write_json_into` or
  `CountReport::write_json_into`. Both append the encoded record.

- Build the tests with the release profile. Generated input and exact
  arithmetic gain most from it.
- Give a costly property its own number of cases with `Config::with_cases`. Use
  `Config::with_env_cases` where a nightly run asks for more than a local one.
- Name a filter with `--exact` to run one case, and `--quick` to look at a
  benchmark before its full run.
- Count instructions with `bench::counter` on Linux where the time of a busy
  machine says little.
- For sequential access, call `vectors::VerifiedVectors::parse` once and
  iterate `records()`. Use `record.fields()` to split each row on demand.
  For random access and replay, call `into_compact`. Its `get` takes
  a zero-based record index and returns a line number and a field slice.
  Use `into_indexed` for a slice of `Record` values with a field vector
  per row. Both reuse the verified headers and digest check.
  `VectorFile::parse` verifies and builds the latter index in one call.
- Reuse a string with `Recorder::render_into` and `Choices::write_hex`.
  Both append. Clear the string first to replace its contents.
  Send a dump directly to a formatter with `text::write_hex_dump`.
- Use `rng::shuffle` to permute a mutable slice without cloning the items.

## Maximum throughput

These are the 0.1.0 medians with their bootstrap intervals of 95 percent, over 100
samples. The build is release for the default `x86-64` target, set with
`RUSTFLAGS="-C target-cpu=x86-64"`.

| Operation | Median | Interval |
| --- | --- | --- |
| A passing property over byte vectors of up to 31 items, 256 cases | 44.8 µs | 42.8 to 47.0 µs |
| Parse a numeral of 11 digits and round it to an `f64` with `exact` | 4.38 µs | 3.89 to 4.59 µs |
| Parse a vector file of 4,096 records and check its digest | 355 µs | 340 to 377 µs |
| Dump 65,536 bytes as hexadecimal digits | 837 µs | 817 to 848 µs |

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3 and
rustc 1.103.0-nightly (47a8f579a) with LLVM 23.1.8 and Cargo 1.103.0-nightly
(27b02cce6), one thread. Other work kept the machine busy during the run.
Allocations, the size of a program and the time to compile it were not measured.
Repeat the run with the command below.

```sh
make bench CRATE=thin-rust-testkit
```

## Minimum memory

- A property holds one case at a time. The limits of its collections bound it.
- A `prop::Choices` record grows with the draws of a case. A case that draws
  without end stops with an error at a fixed limit. The runner releases a
  record with capacity above 64 KiB before starting the next case.
- A module on WebAssembly accepts at most 1 MiB for one text from its host, and
  refuses a longer one before it allocates.
- `vectors::Recorder` keeps the whole body until it renders the file.

### Allocation comparison

The same single-threaded caller uses 0.1.0 at `5795849` and 0.1.1 with
the same local dependencies. The machine is the one above, running
Linux 7.3.8. Both builds use `rustc --edition=2024 -Copt-level=3` for the
default x86-64 target. Each column gives **0.1.0 → 0.1.1**. A
`thin-rust-alloc-probe` current-thread window covers the named operation,
including any returned storage, with fixtures prepared beforehand. Calls
include reallocations. Peak is the span of live bytes in the window.

| Operation | Calls | Requested bytes | Retained bytes | Peak bytes |
| --- | ---: | ---: | ---: | ---: |
| Record 128 rows of `a`, `b`, `c` | 392 → 8 | 2,424 → 2,040 | 1,024 → 1,024 | 1,025 → 1,024 |
| Record 128 rows of `\0`, `\x80`, `é` | 521 → 9 | 5,880 → 4,088 | 2,048 → 2,048 | 2,056 → 2,048 |
| Render the plain rows | 2 → 1 | 1,088 → 868 | 1,024 → 868 | 1,088 → 868 |
| Parse and index the plain rows | 136 → 130 | 16,448 → 12,416 | 12,416 → 12,416 | 12,480 → 12,416 |
| Run 128 passing cases with one draw each | 128 → 1 | 8,192 → 64 | 0 → 0 | 64 → 64 |
| Encode 32 full-width draws to bytes | 4 → 1 | 480 → 256 | 256 → 256 | 256 → 256 |
| Encode those draws to hex | 5 → 1 | 992 → 512 | 512 → 512 | 768 → 512 |
| Median absolute deviation of 100 samples | 2 → 1 | 1,600 → 800 | 0 → 0 | 1,600 → 800 |
| Estimates of the same samples | 7 → 3 | 164,000 → 81,600 | 0 → 0 | 160,800 → 80,800 |
| Dump 65,536 bytes | 1 → 1 | 221,184 → 221,184 | 221,184 → 221,184 | 221,184 → 221,184 |
| Dump 65,537 bytes | 2 → 1 | 663,579 → 221,194 | 442,386 → 221,194 | 442,386 → 221,194 |

Both files have just the required headers. Verifying either file with
`VerifiedVectors` takes one allocation of 128 bytes for headers, all
retained. Iterating every field takes none. A separate caller uses the same
compiler and fixtures. Verifying either file and building `CompactVectors`
takes three allocations. The headers take 128 bytes, the row index takes
2,048 bytes and the 384 field references take 6,144 bytes. Requested,
retained and peak bytes each total 8,320. A forward pass and reverse
lookups allocate nothing. A file with only the required headers takes
one allocation of 128 bytes with either index.

For 128 rows of `f` with widths cycling from one to nine fields, parsing
with `VectorFile` takes 214 calls and requests 24,960 bytes. Retained
and peak bytes are both 18,688. Verifying and building `CompactVectors`
takes three calls and 12,304 bytes requested, retained and at peak.

Rendering into an empty string with sufficient capacity, writing the
replay digits and writing either dump to such a string also take no
allocations.

The property draws from `0u64..33`. The replay draws use `u64::MAX` as
their bound. Both use seed 17. A separate window from the first draw until
the next case starts measures 64 retained bytes for one draw, 65,536 for
4,096 draws and zero for 4,097 draws. The last case peaks at 131,072 bytes
before the runner releases that buffer.

The samples are all 7.0. `Estimates::from_samples` takes ownership of the
existing vector, with two iterations per sample, no throughput and seed 17.
The dumps use bytes of value 42. These counts give no timing estimate.

### Workloads in 0.1.3

Run the single-thread counter separately from timing. Add `-- --counts`
on Linux with access to perf instruction events. Set `THIN_TESTKIT_SIZE`
to change the byte bound, record count and number of cases in the
corresponding rows. Decimal and estimate inputs are fixed.

```sh
cargo bench --locked -p thin-rust-testkit --bench thin-rust-testkit-counts
```

On the machine and compiler above, a release build with default target
features and one thread gives these current-thread counts. Calls include
resizes. Preparation precedes each window. Dropping an input allocated
before a window can give a negative change in retained bytes.

| Workload | Calls | Requested bytes |
| --- | ---: | ---: |
| Resident comparison of 4,096 bytes | 0 | 0 |
| Verify and scan 4,096 two-field rows | 1 | 128 |
| Write estimates of 100 samples into reserved space | 0 | 0 |
| Parse and round `12345.678901` | 13 | 164 |
| Borrow 256 byte vectors with lengths below 4,096 and seed 1, retaining up to 128 KiB of draws | 14 | 271,728 |

## Trade-offs

- Verification scans the complete file before exposing a record. Lazy
  iteration scans it again on each pass. `VectorFile` indexes in one
  extra pass and retains a vector of fields per row. `CompactVectors`
  first counts fields to size the shared table, then fills both tables.
  Both indexes borrow the file for as long as the index lives.
- Shrinking replays a property up to 8,192 times. Lower
  `Config::max_shrink_iters` for a slow property and accept a larger
  counterexample.
- `exact` uses schoolbook arithmetic, because an oracle has to be plainly right.
  Do not call it in code that ships.
- `scalars::run` probes each boundary of a set, not each scalar. It finds a
  scanner whose range ends in the wrong place, and not one that misses a scalar
  in the middle of a range.
- A panic ends a run on WebAssembly at the first failing case. Run the native
  suite first, which reports every failure.
- The Node host keeps previous failures and requested success names for a
  WebAssembly panic. A host without the optional report protocol receives
  the complete pending report per case. Large failure lists and `--show-output`
  can require quadratic work on such a host.
- Cases on several threads share the processor. Measure with `bench`, not with
  the elapsed time of a suite.
