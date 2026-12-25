<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-crc32`

The cost of a checksum is one pass over the bytes. See the
[README](README.md) for the items.

## Automatic

- On x86-64 an input of 256 bytes or more runs on 512-bit carry-less
  multiplication, which folds 256 bytes at a time. An input of 64 bytes or
  more, or a processor without AVX-512, takes the 128-bit form, which folds
  64 bytes at a time.
- 64-bit Arm runs the `crc32` instructions, eight bytes in each.
- Every other input runs on sixteen tables, which take sixteen bytes at a
  time.
- The standard library detects the features once, and each later call reads
  its stored answer. A `Crc32` keeps the path that it chose when it was made.

## Opt-in

- Pass a message that you hold whole to one call of `Crc32::checksum`.
- Give `update` parts of 256 bytes or more. Each part folds on its own, so
  many short ones take the slower steps.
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

| Operation | 16 bytes | 64 bytes | 256 bytes | 1 KiB | 8 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512Vpclmulqdq` | 6.9 (5.7 to 11.2) | 13.4 (11.1 to 21.5) | 23.5 (17.6 to 28.3) | 39.5 (34.5 to 47.5) | 220 (195 to 339) | 25,350 (23,447 to 29,046) |
| `X86Pclmulqdq` | 8.9 (6.4 to 10.1) | 15.6 (11.8 to 22.2) | 39.1 (29.4 to 49.2) | 110 (101 to 174) | 811 (769 to 1,089) | 113,482 (98,064 to 152,069) |
| `Portable` | 5.5 (4.6 to 7.3) | 21.3 (17.6 to 29.7) | 113 (106 to 240) | 487 (470 to 587) | 4,056 (3,961 to 5,518) | 553,856 (509,034 to 971,566) |
| `Crc32::checksum` | 6.4 (5.0 to 10.5) | 16.5 (10.7 to 23.4) | 19.3 (16.5 to 28.8) | 36.7 (32.4 to 56.4) | 219 (192 to 280) | 29,778 (25,959 to 32,791) |
| `Crc32`, one `update` | 10.7 (10.0 to 15.2) | 15.0 (12.4 to 22.2) | 28.9 (19.7 to 48.0) | 43.1 (35.1 to 52.9) | 267 (256 to 299) | 22,906 (22,347 to 30,722) |

They show the gain of each unsafe call on this machine. The one into the
128-bit kernel makes a checksum 2.9 times as fast at 256 bytes and 5.0 times
at 8 KiB. The one into the 512-bit kernel makes it another 1.7 times as fast
at 256 bytes and 3.7 times at 8 KiB. Below 256 bytes both take the same steps,
and below 64 bytes all three paths do.

A build for a newer processor changes the code of each path. These are the
medians in nanoseconds in such builds on the same machine. `native` is the
build for its own processor.

| `target-cpu` | Input | `Portable` | `X86Pclmulqdq` | `X86Avx512Vpclmulqdq` |
| --- | --- | --- | --- | --- |
| `x86-64-v3` | 64 bytes | 28.1 | 17.8 | 16.6 |
| `x86-64-v3` | 256 bytes | 124 | 34.1 | 25.6 |
| `x86-64-v3` | 8 KiB | 4,162 | 926 | 261 |
| `x86-64-v3` | 1 MiB | 531,434 | 114,882 | 29,792 |
| `x86-64-v4` | 64 bytes | 63.2 | 14.2 | 15.1 |
| `x86-64-v4` | 256 bytes | 256 | 32.4 | 23.8 |
| `x86-64-v4` | 8 KiB | 8,096 | 872 | 221 |
| `x86-64-v4` | 1 MiB | 1,070,124 | 103,771 | 26,535 |
| `native` | 64 bytes | 45.6 | 9.7 | 9.2 |
| `native` | 256 bytes | 241 | 24.3 | 19.3 |
| `native` | 8 KiB | 8,072 | 837 | 203 |
| `native` | 1 MiB | 1,068,628 | 105,649 | 28,610 |

The order of the paths holds in every build from 256 bytes on. The portable
path takes about twice as long in the last two builds as in the others.

### WebAssembly

WebAssembly has no instruction for this work and runs the portable path. Run
by Node.js 27, a checksum takes 42.5 ns (33.5 to 55.4) for 64 bytes, 153 ns
(134 to 468) for 256 bytes, 4,441 ns (4,281 to 5,473) for 8 KiB and 620,409 ns
(539,836 to 984,373) for 1 MiB. A caller outside the repository timed it from
JavaScript over 25 batches, startup excluded.

### 64-bit Arm

No measurement of the Arm paths is recorded, so nothing is claimed for them.
The CI job `NEON kernels` compares both with the portable path and times them.

| Operation | 16 bytes | 64 bytes | 256 bytes | 1 KiB | 8 KiB | 1 MiB |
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
then times 25 batches. It prints each path that the machine can run.

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for
  each of them.
- A `Crc32` holds a register and its path, and no input.
- The portable path reads 16 KiB of constant tables. Inputs below 64 bytes and
  the last bytes of longer ones use them on x86-64 as well.

## Trade-offs

- `Crc32::checksum` and `Crc32Backend::checksum` give the same value. Name a
  path only to compare or time it: a named path does not follow the
  processor.
- The order of the paths is fixed and comes from these measurements on
  x86-64. Another processor with the same features can rank them differently.
- The hardware paths add two unsafe calls, each behind a check of the
  features. Both are in `src/kernel.rs`.
