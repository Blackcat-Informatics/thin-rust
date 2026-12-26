<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-sha1`

The cost of a digest is one compression for each block of 64 bytes of the
padded message. See the [README](README.md) for the items.

## Automatic

- The SHA extensions of x86-64 or the SHA1 instructions of 64-bit Arm run
  where the processor has them. The standard library detects the features
  once, and each later hasher reads its stored answer.
- Whole blocks are read where they lie. A hasher copies only what does not
  fill a block.

## Opt-in

- Hash a message that you hold whole with one call of `digest`.
- Clone a hasher that has absorbed a common prefix, in place of hashing the
  prefix again.
- Keep one hasher and call `finalize_reset` for one message after another.
- Without the `std` feature, state the processor features in the build
  target, such as `-C target-feature=+sha,+sse4.1,+ssse3` for x86-64 or
  `-C target-feature=+sha2` for 64-bit Arm.

## Maximum throughput

These are medians in nanoseconds for one call of the one-shot function, with
the least and the greatest of 101 batches in brackets. The build is release
for the default `x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Input | `X86Sha` | Portable |
| --- | --- | --- |
| 32 bytes | 74.0 (72.8 to 79.5) | 208.6 (178.9 to 276.3) |
| 64 bytes | 86.4 (82.1 to 98.3) | 365.6 (323.3 to 499.7) |
| 256 bytes | 218.7 (205.8 to 222.9) | 976.3 (785.5 to 1,318.6) |
| 1 KiB | 720.2 (708.3 to 731.3) | 2,978.7 (2,589.4 to 4,333.4) |
| 8 KiB | 5,411.7 (5,370.1 to 5,567.9) | 22,859.4 (19,420.2 to 31,073.7) |
| 1 MiB | 686,839.6 (684,179.8 to 698,253.0) | 2,618,507.0 (2,456,482.0 to 3,728,099.5) |

The call in `detected`, the only unsafe code, makes SHA-1 2.8 to 4.5 times as
fast as the portable path at the median. The batches of the two paths overlap
at no length.

The same build for its own processor, `-C target-cpu=native`:

| Input | `X86Sha` | Portable |
| --- | --- | --- |
| 32 bytes | 62.2 (60.1 to 63.5) | 181.3 (145.6 to 216.5) |
| 64 bytes | 73.3 (70.7 to 78.7) | 211.3 (170.9 to 365.9) |
| 256 bytes | 197.1 (195.2 to 211.2) | 496.4 (402.7 to 752.4) |
| 1 KiB | 699.7 (694.3 to 715.7) | 1,576.1 (1,353.9 to 2,260.5) |
| 8 KiB | 5,392.0 (5,359.8 to 6,487.1) | 12,662.2 (9,981.0 to 19,661.8) |
| 1 MiB | 686,333.4 (681,664.8 to 716,166.2) | 1,751,485.5 (1,300,688.8 to 2,397,856.5) |

### Against the source of the move

The crate comes from the SHA-1 module of PurRDF. One program timed both on
the same input in 101 alternating pairs of batches. This is the median over
the pairs of the time here divided by the time there.

| Build | Path | 32 bytes | 64 bytes | 256 bytes | 1 KiB | 8 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `x86-64` | `X86Sha` | 0.994 | 1.014 | 1.001 | 1.000 | 1.001 | 1.001 |
| `x86-64` | portable | 0.995 | 0.991 | 1.001 | 1.000 | 1.000 | 1.001 |
| `native` | `X86Sha` | 1.007 | 1.021 | 1.009 | 1.003 | 1.000 | 1.001 |
| `native` | portable | 0.988 | 0.999 | 0.999 | 1.002 | 1.010 | 1.005 |
| WebAssembly | portable | 0.999 | 1.003 | 1.008 | 1.002 | 0.997 | 0.991 |

Except on `X86Sha` at 64 bytes, the ratios lie between 0.988 and 1.010.
There the crate takes 1.4 to 2.1 percent longer than its source at the
median.

A WebAssembly build has the portable path alone and contains no unsafe code.
These are medians in nanoseconds for one call, run by Node.js 27.0.0 with
startup excluded and timed from JavaScript over 101 batches.

| Input | Portable in WebAssembly |
| --- | --- |
| 32 bytes | 236.3 (208.2 to 494.2) |
| 64 bytes | 465.3 (390.1 to 718.5) |
| 256 bytes | 1,304.8 (949.4 to 2,223.9) |
| 1 KiB | 4,383.7 (3,196.4 to 6,676.2) |
| 8 KiB | 31,711.0 (23,621.6 to 57,549.8) |
| 1 MiB | 3,800,948.5 (3,008,547.0 to 6,824,955.5) |

### 64-bit Arm

These are medians of 25 samples from the CI job `NEON kernels` on a hosted
64-bit Arm runner (`ubuntu-24.04-arm`), in a release build with the `std`
feature. `Aarch64Sha1` and Portable name the path; `digest` follows the
processor.

| Input | `Aarch64Sha1` | Portable | `digest` |
| --- | --- | --- | --- |
| 32 bytes | 65.63 ns | 177.4 ns | 62.51 ns |
| 64 bytes | 115.5 ns | 326.7 ns | 116.1 ns |
| 256 bytes | 265.7 ns | 768.8 ns | 264.6 ns |
| 1 KiB | 844.7 ns | 2.538 µs | 844.2 ns |
| 8 KiB | 6.230 µs | 19.01 µs | 6.231 µs |
| 1 MiB | 790.1 µs | 2.408 ms | 790.7 µs |

The SHA1 instructions take 0.33 to 0.37 of the portable time at every
length. One run on one hosted machine gives these figures.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with Linux 7.3 and rustc
1.103.0-nightly (47a8f579a), one thread. Other work kept the machine busy
during the runs, which widens the spread. Compare the columns of one row.
Repeat a measurement of this crate with the command below.

```sh
make bench CRATE=thin-rust-sha1
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for
  each of them.
- A hasher holds its state, one partial block, two counts and one function
  pointer.
- Build without the `std` feature for a target that has the features of one
  path. The run-time detection is then left out.

## Trade-offs

- `digest` and `digest_with_backend` give the same bytes. Name a path only to
  compare or time it: a named path does not follow the processor.
- The order of the paths is fixed. On x86-64 it comes from the measurements
  above and on 64-bit Arm from the hosted figures.
- Dropping a hasher overwrites its message bytes.
- The hardware path adds one unsafe call, behind a check of the features, in
  `src/kernel.rs`.
