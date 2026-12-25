<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-testkit`

The time of a suite is mostly the time of the code under test. The crate keeps
its own part small and spends freely on a failure. See the [README](README.md)
for the modules.

## Automatic

- `harness` runs cases on as many threads as the machine offers. A program with
  one case, or with one that a filter leaves, starts none.
- A passing case of `prop` costs its draws, their record and the value made from
  them. Shrinking runs only after a failure.
- `vectors::VectorFile` borrows its fields from the file and hashes the body
  while it reads. It copies no line.
- `text::hex_dump` writes into one buffer of the right size.
- `bench` takes the seed of its bootstrap from the name of the benchmark, so the
  same samples give the same interval.

## Opt-in

- Build the tests with the release profile. Generated input and exact
  arithmetic gain most from it.
- Give a costly property its own number of cases with `Config::with_cases`. Use
  `Config::with_env_cases` where a nightly run asks for more than a local one.
- Name a filter with `--exact` to run one case, and `--quick` to look at a
  benchmark before its full run.
- Count instructions with `bench::counter` on Linux where the time of a busy
  machine says little.

## Maximum throughput

These are medians with their bootstrap intervals of 95 percent, over 100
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
  without end stops with an error at a fixed limit.
- A module on WebAssembly accepts at most 1 MiB for one text from its host, and
  refuses a longer one before it allocates.
- `vectors::Recorder` keeps the whole body until it renders the file.

## Trade-offs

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
- Cases on several threads share the processor. Measure with `bench`, not with
  the elapsed time of a suite.
