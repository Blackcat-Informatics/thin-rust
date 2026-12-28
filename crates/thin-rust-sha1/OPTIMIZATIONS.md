<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-sha1`

The cost of a digest is one compression for each block of 64 bytes of the
padded message. See the [README](README.md) for the items.

## Resources

Check legacy digests with `digest_many_into`. Supply the destination for the
batch. The hashers keep partial blocks inline.

## Automatic

- The SHA extensions of x86-64 or the SHA1 instructions of 64-bit Arm run
  where the processor has them. The standard library detects the features
  once, and each later hasher reads its stored answer.
- Whole blocks are read where they lie. A hasher copies only what does not
  fill a block.
- Construction keeps the function found during path selection.
  `finalize_reset` restores the five words and length after the last
  compression clears the block. A standalone reset still wipes the block.

## Opt-in

- Hash a message that you hold whole with one call of `digest`.
- Clone a hasher that has absorbed a common prefix, in place of hashing the
  prefix again.
- Keep one hasher and call `finalize_reset` for one message after another.
- Give `Sha1::digest_many_into` one borrowed slice and one 20-byte slot per
  independent message. A short output fails before the first write.
- Without the `std` feature, state the processor features in the build
  target, such as `-C target-feature=+sha,+sse4.1,+ssse3` for x86-64 or
  `-C target-feature=+sha2` for 64-bit Arm.

## Maximum throughput

### Reusing one path across a batch

In 0.1.1 the following times cover 16 messages and 16 caller slots. The
first column of times uses a fresh `Sha1::digest` for each slot. The second
uses one `Sha1::digest_many_into`. Each cell gives the median in nanoseconds
with the minimum and maximum over 25 alternating pairs after five warm-ups.

| Bytes per message | Fresh | Batch |
| --- | --- | --- |
| 32 | 1,297 (1,150 to 1,411) | 973 (952 to 993) |
| 4,096 | 43,760 (43,425 to 78,833) | 43,720 (43,247 to 44,467) |

Each sample repeats the group 1,000 times for short messages or 32 times
for long ones. Each input is a slice of repeated `0x5a`. The caller uses
`black_box` on the inputs and results. One thread runs `X86Sha` on an AMD
Ryzen AI Max+ 395 with 93 GiB, x86-64 Linux 7.3 and rustc 1.103.0-nightly
(`47a8f579a`, `-O`, default target features). Other work shares the host.
The short cases separate here. The long cases overlap. Neither batch
requests any heap bytes under `CurrentThreadWindow`.

In the optimized LLVM output of `finalize_reset` the same compiler emits
one 64-byte clear in 0.1.1 and two in 0.1.0. This counts buffer writes,
separate from padding.

### Single digests

These are medians in nanoseconds for one call of the one-shot function, with
the least and the greatest of 101 batches in brackets. The build is release
for the default `x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Input | `X86Sha` | Portable |
| --- | --- | --- |
| 32 bytes | 69.6 (57.3 to 198.8) | 213.5 (171.2 to 364.4) |
| 64 bytes | 77.6 (69.3 to 146.2) | 436.7 (371.8 to 572.1) |
| 256 bytes | 171.6 (157.3 to 360.2) | 1,072.3 (953.3 to 1,523.9) |
| 1 KiB | 577.8 (516.1 to 1,468.1) | 3,602.5 (3,244.7 to 9,331.8) |
| 8 KiB | 4,714.4 (3,870.6 to 9,037.7) | 26,897.1 (21,807.7 to 59,155.0) |
| 1 MiB | 599,757.2 (511,931.0 to 1,128,385.4) | 3,256,489.0 (2,715,640.0 to 6,478,978.5) |

The call in `detected`, the only unsafe code, makes SHA-1 3.1 to 6.3 times as
fast as the portable path at the median. The batches of the two paths overlap
at 32 bytes alone.

The same build for its own processor, `-C target-cpu=native`:

| Input | `X86Sha` | Portable |
| --- | --- | --- |
| 32 bytes | 63.5 (60.2 to 125.3) | 187.5 (164.7 to 267.7) |
| 64 bytes | 73.9 (69.4 to 227.8) | 367.3 (297.1 to 871.4) |
| 256 bytes | 199.3 (194.1 to 454.4) | 850.7 (702.0 to 1,232.6) |
| 1 KiB | 700.9 (694.7 to 850.9) | 2,621.8 (2,379.5 to 3,497.3) |
| 8 KiB | 5,402.1 (5,363.2 to 7,187.0) | 20,553.0 (18,150.1 to 27,464.4) |
| 1 MiB | 691,253.4 (684,794.8 to 1,288,052.0) | 2,683,706.0 (2,241,883.5 to 3,323,592.0) |

### Against the source of the move

The crate comes from the SHA-1 module of PurRDF. One program timed both on
the same input in alternating pairs of batches: 401 pairs for `X86Sha` and
101 for the portable path. This is the median over the pairs of the time here
divided by the time there.

| Build | Path | 32 bytes | 64 bytes | 256 bytes | 1 KiB | 8 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `x86-64` | `X86Sha` | 0.994 | 0.989 | 0.997 | 0.998 | 1.000 | 1.000 |
| `x86-64` | portable | 0.995 | 0.991 | 1.001 | 1.000 | 1.000 | 1.001 |
| `native` | `X86Sha` | 1.001 | 0.998 | 0.998 | 1.000 | 1.000 | 1.000 |
| `native` | portable | 0.988 | 0.999 | 0.999 | 1.002 | 1.010 | 1.005 |
| WebAssembly | portable | 0.999 | 1.003 | 1.008 | 1.002 | 0.997 | 0.991 |

The ratios lie between 0.988 and 1.010.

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

These are medians for one call from one run of the CI job `NEON kernels` on one
hosted machine, with the 95% bootstrap interval of the median over 25 samples
in brackets. The runner is `ubuntu-24.04-arm` with the image version
`20261213.212.1`, with rustc 1.103.0-nightly (6f5af70d5), a release build and
the `std` feature. `Aarch64Sha1` and Portable name the path; `digest` follows
the processor.

| Input | `Aarch64Sha1` | Portable | `digest` |
| --- | --- | --- | --- |
| 32 bytes | 65.21 ns (65.18 to 65.32) | 178.1 ns (178.0 to 178.3) | 61.46 ns (61.40 to 61.54) |
| 64 bytes | 115.8 ns (115.8 to 115.8) | 327.4 ns (327.2 to 327.6) | 115.6 ns (115.5 to 115.6) |
| 256 bytes | 261.1 ns (261.0 to 261.1) | 770.2 ns (769.4 to 771.1) | 261.1 ns (261.0 to 261.2) |
| 1 KiB | 839.3 ns (839.2 to 839.4) | 2.535 µs (2.533 to 2.538) | 839.1 ns (839.1 to 839.5) |
| 8 KiB | 6.187 µs (6.186 to 6.189) | 18.98 µs (18.97 to 18.99) | 6.186 µs (6.185 to 6.188) |
| 1 MiB | 783.9 µs (783.6 to 784.5) | 2.402 ms (2.400 to 2.405) | 784.1 µs (783.9 to 784.4) |

The SHA1 instructions take 0.33 to 0.37 of the portable time at every
length.

### Machine and command

The x86-64 and WebAssembly tables come from an AMD Ryzen AI Max+ 395 with
Linux 7.3 and rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept
the machine busy during the runs, which widens the spread. The load average on
its 32 logical processors was 75 to 80 while the two x86-64 time tables were
taken. Compare the columns of one row. Repeat a measurement of this crate with
the command below.

```sh
make bench CRATE=thin-rust-sha1
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` checks single messages
  and stream reuse.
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
