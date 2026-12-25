<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-crc32`

The cost of a checksum is one pass over the bytes. See the
[README](README.md) for the items.

## Automatic

- On x86-64 an input of 128 bytes or more runs on 512-bit carry-less
  multiplication, which folds 64 bytes at a time and from 256 bytes on 256 at a
  time. An input of 16 bytes or more, or a processor without AVX-512, takes the
  128-bit form, which folds 16 or 64 bytes at a time.
- The last bytes that fill no block of 16 are folded as well. No length stands
  out just below a block.
- 64-bit Arm runs the `crc32` instructions, eight bytes in each, and one of
  four, two and one for the rest.
- Every other input runs on sixteen tables, which take sixteen bytes at a
  time, then eight, then four.
- The standard library detects the features once, and each later call reads
  its stored answer. A `Crc32` keeps the path that it chose when it was made.

## Opt-in

- Pass a message that you hold whole to one call of `Crc32::checksum`.
- Give `update` parts of 256 bytes or more. Each part folds and reduces on its
  own, so many short ones take the slower steps.
- Copy a `Crc32` to branch from a common prefix, in place of reading the
  prefix again.
- Without the `std` feature, state the processor features in the build
  target, such as `-C target-feature=+pclmulqdq,+sse4.1` for x86-64 or
  `-C target-feature=+crc` for 64-bit Arm. No `x86-64` level enables
  `pclmulqdq`.

## Maximum throughput

These are medians in nanoseconds for one call, with the least and the
greatest of 25 batches in brackets. The build is release for the default
`x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Bytes | `X86Avx512Vpclmulqdq` | `X86Pclmulqdq` | `Portable` | `Crc32::checksum` | `Crc32`, one `update` |
| --- | --- | --- | --- | --- | --- |
| 1 | 12.5 (10.7 to 14.1) | 11.6 (10.6 to 17.6) | 10.0 (9.8 to 16.4) | 12.1 (11.6 to 15.8) | 5.0 (4.5 to 9.1) |
| 7 | 14.2 (12.6 to 31.0) | 13.1 (12.7 to 21.6) | 11.7 (7.5 to 14.8) | 15.2 (12.5 to 21.1) | 10.7 (5.5 to 14.2) |
| 8 | 14.7 (11.9 to 23.9) | 13.7 (10.0 to 19.5) | 11.2 (9.3 to 14.4) | 12.5 (7.1 to 15.1) | 11.3 (6.5 to 14.2) |
| 9 | 14.8 (13.6 to 16.4) | 14.1 (12.8 to 20.9) | 11.8 (11.1 to 13.7) | 13.4 (9.7 to 15.9) | 11.7 (5.7 to 14.6) |
| 15 | 18.1 (16.4 to 21.7) | 15.6 (12.2 to 29.8) | 13.2 (7.6 to 15.1) | 15.7 (14.1 to 22.3) | 13.9 (9.2 to 17.0) |
| 16 | 14.5 (8.4 to 17.7) | 13.6 (12.5 to 17.5) | 13.0 (12.6 to 13.5) | 13.8 (11.6 to 17.4) | 12.3 (9.4 to 14.2) |
| 17 | 16.7 (10.3 to 18.5) | 18.7 (16.3 to 21.5) | 13.1 (11.2 to 16.0) | 15.6 (14.4 to 21.1) | 12.3 (11.1 to 14.5) |
| 31 | 16.3 (10.2 to 20.1) | 15.2 (10.7 to 22.6) | 21.5 (17.4 to 23.0) | 15.1 (14.2 to 25.2) | 12.7 (8.7 to 15.3) |
| 32 | 17.3 (10.3 to 21.0) | 15.4 (9.5 to 16.2) | 16.8 (10.4 to 18.2) | 15.9 (9.3 to 18.6) | 13.2 (9.6 to 17.8) |
| 33 | 19.5 (18.2 to 24.2) | 19.8 (10.8 to 40.1) | 17.8 (10.6 to 20.3) | 19.1 (13.1 to 21.5) | 15.0 (11.8 to 19.6) |
| 48 | 17.6 (11.6 to 22.1) | 21.2 (20.8 to 29.6) | 22.1 (20.7 to 24.8) | 17.8 (10.9 to 21.9) | 12.2 (10.1 to 16.9) |
| 63 | 23.4 (14.6 to 25.8) | 21.4 (19.8 to 22.5) | 30.7 (28.6 to 36.7) | 19.2 (12.5 to 25.2) | 13.1 (9.1 to 15.6) |
| 64 | 22.8 (22.3 to 24.7) | 20.9 (18.4 to 33.1) | 31.7 (30.3 to 45.4) | 13.8 (12.2 to 28.9) | 14.5 (9.6 to 17.0) |
| 65 | 27.0 (24.1 to 29.3) | 20.9 (20.1 to 28.9) | 33.5 (27.6 to 82.4) | 15.6 (14.2 to 26.4) | 17.7 (15.9 to 23.7) |
| 127 | 30.5 (26.9 to 54.7) | 27.8 (22.6 to 34.9) | 59.6 (58.2 to 75.5) | 27.6 (18.8 to 37.3) | 21.6 (15.5 to 29.6) |
| 128 | 23.3 (22.4 to 33.2) | 28.7 (18.8 to 35.8) | 59.5 (56.0 to 72.5) | 24.9 (16.1 to 25.9) | 19.6 (14.1 to 24.0) |
| 255 | 34.8 (28.7 to 58.1) | 46.4 (39.6 to 63.6) | 102 (98.5 to 118) | 33.3 (23.2 to 42.1) | 32.5 (26.6 to 35.8) |
| 256 | 28.0 (24.9 to 31.2) | 43.7 (35.8 to 88.6) | 103 (98.4 to 166) | 25.0 (17.0 to 32.1) | 22.5 (15.8 to 41.6) |
| 257 | 30.9 (27.9 to 31.8) | 45.7 (41.2 to 59.6) | 102 (99.5 to 162) | 25.5 (19.2 to 33.6) | 21.6 (17.9 to 40.1) |
| 1 KiB | 49.6 (34.7 to 63.8) | 142 (118 to 211) | 407 (390 to 452) | 29.6 (24.4 to 45.7) | 39.1 (32.1 to 58.6) |
| 8 KiB | 232 (207 to 368) | 1,020 (799 to 1,342) | 2,793 (2,729 to 3,872) | 161 (142 to 236) | 174 (130 to 268) |
| 1 MiB | 28,387 (25,007 to 36,783) | 137,019 (126,182 to 198,718) | 373,880 (329,730 to 539,057) | 20,910 (16,448 to 27,140) | 17,912 (16,677 to 24,433) |

They show the gain of each unsafe call on this machine. The one into the
128-bit kernel makes a checksum 1.4 times as fast at 63 bytes, 2.4 times at
256 bytes and 2.7 times at 8 KiB. The one into the 512-bit kernel makes it
another 1.3 times as fast at 255 bytes, 1.6 times at 256 bytes and 4.4 times at
8 KiB. Below 128 bytes both take the same steps, below 32 bytes no path is
faster beyond the spread, and below 16 bytes all three take the same steps.

A build for a newer processor changes the code of each path. These are the
medians in nanoseconds in such builds on the same machine. `native` is the
build for its own processor.

| `target-cpu` | Input | `Portable` | `X86Pclmulqdq` | `X86Avx512Vpclmulqdq` |
| --- | --- | --- | --- | --- |
| `x86-64-v3` | 15 bytes | 17.5 | 20.3 | 20.0 |
| `x86-64-v3` | 48 bytes | 25.6 | 19.7 | 21.7 |
| `x86-64-v3` | 63 bytes | 36.1 | 22.0 | 43.8 |
| `x86-64-v3` | 64 bytes | 29.8 | 20.7 | 48.6 |
| `x86-64-v3` | 255 bytes | 102 | 50.3 | 51.9 |
| `x86-64-v3` | 256 bytes | 97.0 | 43.0 | 33.9 |
| `x86-64-v3` | 8 KiB | 2,755 | 1,052 | 272 |
| `x86-64-v3` | 1 MiB | 358,692 | 113,305 | 30,369 |
| `x86-64-v4` | 15 bytes | 14.2 | 16.1 | 14.8 |
| `x86-64-v4` | 48 bytes | 23.7 | 20.5 | 21.0 |
| `x86-64-v4` | 63 bytes | 30.5 | 19.5 | 21.1 |
| `x86-64-v4` | 64 bytes | 28.6 | 18.8 | 20.5 |
| `x86-64-v4` | 255 bytes | 90.8 | 42.0 | 35.3 |
| `x86-64-v4` | 256 bytes | 101 | 41.7 | 26.3 |
| `x86-64-v4` | 8 KiB | 2,615 | 872 | 278 |
| `x86-64-v4` | 1 MiB | 341,350 | 103,684 | 28,069 |
| `native` | 15 bytes | 23.0 | 20.1 | 9.5 |
| `native` | 48 bytes | 30.9 | 21.9 | 16.1 |
| `native` | 63 bytes | 29.0 | 37.2 | 13.9 |
| `native` | 64 bytes | 23.9 | 24.4 | 25.7 |
| `native` | 255 bytes | 161 | 52.2 | 22.8 |
| `native` | 256 bytes | 158 | 62.7 | 21.2 |
| `native` | 8 KiB | 2,967 | 850 | 267 |
| `native` | 1 MiB | 383,819 | 158,656 | 19,293 |

The order of the paths holds in every build from 256 bytes on. The portable
path keeps the lookups of a step in groups of four. Without that the compiler
turns them into gathers of AVX-512 in the last two builds, and 1 MiB takes
about three times as long there. In the other builds it takes about 1.5 times
as long, because every lookup then waits for the step before.

### WebAssembly

WebAssembly has no instruction for this work and runs the portable path. These
are medians in nanoseconds for one checksum under Node.js 27, with the least and
the greatest of 25 batches in brackets. A caller outside the repository timed it
from JavaScript, startup excluded. The second build is the same code with
`-C target-feature=+simd128`, run in turn with the first, and the last column
is the median ratio of a pair, second to first.

| Bytes | Portable build | With `simd128` | Ratio |
| --- | --- | --- | --- |
| 16 | 13.5 (10.6 to 18.1) | 14.3 (10.7 to 23.2) | 1.01 |
| 64 | 40.6 (32.5 to 50.7) | 40.6 (29.3 to 49.6) | 1.00 |
| 256 | 148 (102 to 175) | 141 (102 to 176) | 0.94 |
| 1 KiB | 493 (402 to 641) | 517 (400 to 676) | 1.03 |
| 8 KiB | 4,345 (3,582 to 8,035) | 4,385 (3,185 to 7,320) | 0.99 |
| 1 MiB | 585,829 (493,262 to 719,134) | 587,183 (491,292 to 773,037) | 0.98 |

The instructions of `simd128` change nothing beyond the spread.

### 64-bit Arm

No measurement of the Arm paths is recorded, so nothing is claimed for them, and
the order of the two hardware paths is not measured. The CI job `NEON kernels`
compares both with the portable path and times them. Its table ends with the
fastest path at each length, which decides the order: `Aarch64Pmull` is selected
from the length at which it is faster than `Aarch64Crc32`, and a path that is
the fastest at no length is not kept.

| Operation | 15 bytes | 63 bytes | 64 bytes | 256 bytes | 8 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `Aarch64Crc32` | not measured | not measured | not measured | not measured | not measured | not measured |
| `Aarch64Pmull` | not measured | not measured | not measured | not measured | not measured | not measured |
| `Portable` | not measured | not measured | not measured | not measured | not measured | not measured |

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the
machine busy during the runs, which widens the spread. Compare the rows of
one build with each other, not one build with the next. Repeat the
measurement with the command below.

```sh
make bench CRATE=thin-rust-crc32
```

The benchmark warms up, doubles the calls in a batch until it takes 4 ms and
then times 25 batches. It prints each path that the machine can run, and the
fastest one at each length.

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for
  each of them.
- A `Crc32` holds a register and its path, and no input.
- The portable path reads 16 KiB of constant tables. On x86-64 only inputs
  below 16 bytes use them, and only the first half.

## Trade-offs

- `Crc32::checksum` and `Crc32Backend::checksum` give the same value. Name a
  path only to compare or time it: a named path does not follow the
  processor.
- The order of the paths is fixed and comes from these measurements on
  x86-64. Another processor with the same features can rank them differently.
- The hardware paths add two unsafe calls, each behind a check of the
  features. Both are in `src/kernel.rs`.
