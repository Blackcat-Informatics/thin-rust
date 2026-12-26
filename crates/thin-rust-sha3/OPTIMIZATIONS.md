<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-sha3`

The cost of a call is the runs of the permutation Keccak-f\[1600\] that it
needs: one for each rate of message, with the padding, and one for each further
rate of output. See the [README](README.md) for the items.

## Automatic

- Whole blocks are added to the state from where they lie. The bytes of an
  incomplete block are copied into a buffer and added when it is full.
- A reader writes whole lanes into the output, and reads of up to eight bytes
  that start a lane are one copy.
- The round constants, rotation offsets and lane permutation are computed at
  compile time, so that the permutation has no table to load.
- Every target runs the same code. The crate has no unsafe code and no kernel
  for processor instructions.

## Opt-in

- Hash a message that you hold whole with one call of `digest`.
- Choose the function by its rate where the format leaves the choice open. A
  higher rate takes in more message for each run: `Sha3_224` more than
  `Sha3_512`, and `Shake128` more than `Shake256`.
- Read output in the pieces that you use. A read does not allocate, and the
  bytes are the same for every size.
- Clone a hasher, a sponge or a reader that has done a common part, in place
  of doing it again.

## Maximum throughput

The code comes from the SHA-3 module of PurRDF, and that module is the measure.
One program holds both and times them in 101 alternating pairs of batches, with
the same inputs. Both overwrite their state, buffer and workspace after use.
The times are medians in nanoseconds for one call: "there" is the module of
PurRDF and "here" this crate.

| Workload | `x86-64` there | `x86-64` here | `native` there | `native` here | WebAssembly there | WebAssembly here |
| --- | --- | --- | --- | --- | --- | --- |
| `Sha3_256`, 32 bytes | 530 | 550 | 540 | 530 | 565 | 561 |
| `Sha3_256`, 136 bytes | 1,064 | 1,078 | 848 | 852 | 965 | 1,001 |
| `Sha3_256`, 1 KiB | 3,965 | 4,009 | 3,234 | 3,295 | 4,273 | 4,200 |
| `Sha3_256`, 1 MiB | 3,921,762 | 3,939,792 | 3,097,757 | 3,113,057 | 4,344,030 | 4,195,145 |
| `Sha3_512`, 64 bytes | 590 | 580 | 456 | 453 | 574 | 570 |
| `Sha3_512`, 1 MiB | 7,556,114 | 7,533,135 | 5,929,553 | 5,911,284 | 7,363,570 | 7,325,991 |
| `Sha3_256`, 8 KiB in updates of 1 byte | 79,320 | 78,048 | 60,314 | 65,144 | 86,958 | 86,366 |
| `Sha3_256`, 8 KiB in updates of 8 bytes | 37,475 | 37,037 | 30,334 | 30,861 | 43,372 | 41,934 |
| `Sha3_256`, 8 KiB in updates of 17 bytes | 33,980 | 34,578 | 29,240 | 29,415 | 40,844 | 41,134 |
| `Sha3_256`, 8 KiB in updates of 64 bytes | 33,418 | 33,786 | 26,712 | 26,695 | 40,318 | 40,149 |
| `Shake128`, 34 bytes in and 840 out by 168 | 2,576 | 2,549 | 2,160 | 2,169 | 3,276 | 3,315 |
| `Shake256`, 3,072 bytes out by 1 | 27,419 | 24,558 | 23,943 | 23,922 | 35,196 | 34,661 |
| `Shake128`, 3,072 bytes out by 3 | 17,342 | 16,049 | 14,164 | 14,207 | 20,165 | 20,428 |
| `Shake256`, 3,072 bytes out by 8 | 13,576 | 13,338 | 11,069 | 10,968 | 16,099 | 16,430 |
| `Shake256`, 3,072 bytes out at once | 11,743 | 11,652 | 9,605 | 9,524 | 13,387 | 13,616 |
| `Shake256`, 128 bytes in and out | 564 | 570 | 353 | 349 | 701 | 684 |

The next table gives the time and the retired instructions here divided by
those there, so a figure below 1 is less here. A time ratio is the median over
the pairs, and each of its cells has two runs.

| Workload | `x86-64` time | `native` time | WebAssembly time | `x86-64` instructions | `native` instructions | WebAssembly instructions |
| --- | --- | --- | --- | --- | --- | --- |
| `Sha3_256`, 32 bytes | 1.00, 1.02 | 0.93, 0.96 | 1.01, 1.00 | 0.997 | 0.991 | 1.004 |
| `Sha3_256`, 136 bytes | 1.00, 1.01 | 0.97, 1.01 | 1.00, 1.02 | 0.998 | 0.995 | 1.002 |
| `Sha3_256`, 1 KiB | 1.00, 1.00 | 0.99, 1.01 | 0.99, 1.01 | 1.000 | 0.998 | 1.000 |
| `Sha3_256`, 1 MiB | 1.00, 1.01 | 1.00, 1.00 | 0.99, 0.99 | 1.001 | 1.000 | 1.000 |
| `Sha3_512`, 64 bytes | 0.98, 0.99 | 1.00, 0.98 | 0.97, 0.98 | 0.993 | 0.987 | 1.000 |
| `Sha3_512`, 1 MiB | 1.00, 0.99 | 1.00, 1.00 | 0.98, 0.99 | 1.000 | 1.000 | 1.000 |
| `Sha3_256`, 8 KiB in updates of 1 byte | 0.98, 0.98 | 1.05, 1.08 | 1.01, 0.99 | 0.980 | 0.988 | 0.964 |
| `Sha3_256`, 8 KiB in updates of 8 bytes | 0.99, 0.99 | 1.01, 1.02 | 1.02, 1.01 | 0.995 | 0.997 | 0.991 |
| `Sha3_256`, 8 KiB in updates of 17 bytes | 1.00, 1.02 | 1.02, 1.01 | 1.02, 1.00 | 0.998 | 0.998 | 0.997 |
| `Sha3_256`, 8 KiB in updates of 64 bytes | 1.01, 1.01 | 1.03, 1.00 | 0.99, 1.01 | 0.999 | 0.999 | 1.002 |
| `Shake128`, 34 bytes in and 840 out by 168 | 0.99, 0.99 | 0.99, 1.01 | 0.97, 1.00 | 0.998 | 0.997 | 1.001 |
| `Shake256`, 3,072 bytes out by 1 | 0.92, 0.90 | 0.99, 1.00 | 1.00, 1.00 | 1.000 | 1.000 | 1.000 |
| `Shake128`, 3,072 bytes out by 3 | 0.93, 0.93 | 1.02, 1.00 | 1.00, 1.00 | 1.000 | 0.993 | 1.000 |
| `Shake256`, 3,072 bytes out by 8 | 0.98, 0.98 | 1.00, 0.99 | 1.02, 1.00 | 0.999 | 0.999 | 1.000 |
| `Shake256`, 3,072 bytes out at once | 1.00, 1.00 | 1.00, 1.00 | 0.99, 1.01 | 0.999 | 0.999 | 1.000 |
| `Shake256`, 128 bytes in and out | 0.98, 1.01 | 0.98, 0.97 | 0.99, 0.97 | 0.992 | 0.992 | 0.996 |

The native builds retire no more instructions here than there on any workload,
within 0.1%. The WebAssembly build retires at most 0.4% more, on a 32-byte
digest, and no more than 0.2% more on any other workload. A time ratio above 1
in a native column therefore comes with no added instructions. The two
permutations have the same mix of instructions and start at different offsets
from a 64-byte boundary, and on this machine the times do not resolve a
difference of a few percent. The greatest is that of 1-byte updates in the
`native` build, 1.05 and 1.08, where the build retires 1.2% fewer instructions.
A `native` build with every function on a 64-byte boundary gave 0.97, 0.98 and
0.98 for that workload in three runs.

The instructions are those of `perf stat`. A WebAssembly count is that of
Node.js with the code compiled once by the optimizing compiler on one thread,
taken as the difference between a run and a run with half as many calls.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory,
Linux 7.3, rustc 1.103.0-nightly (47a8f579a) and Node.js 27 for WebAssembly.
The times in the first table are those of the second run. Other work loaded the
machine heavily, with a load average from 43 to 47, so the times are higher
and more scattered than on a quiet machine. The builds are release with thin
link-time optimization and one code generation unit. The native forms set
`-C target-cpu=x86-64` and `-C target-cpu=native`.

The benchmark of the crate times this crate alone.

```sh
make bench CRATE=thin-rust-sha3
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for
  each of them.
- A hasher and a sponge hold the state of 200 bytes, a buffer of 168 bytes and
  one count. A reader holds the state and its place in the block.
- The permutation keeps a workspace of 280 bytes on the stack.

## Trade-offs

- Every hasher and sponge holds a buffer for the largest rate, so a `Sha3_512`
  hasher, with a rate of 72 bytes, holds 96 bytes that it does not use. The
  buffer keeps a short `update` to one copy, where adding each part to the
  state where it arrives costs a shift across lanes for each call.
- Overwriting costs a fill of the workspace for each run of the permutation, a
  fill of the buffer for each block that passed through it, and fills of the
  state and the buffer at the end.
- The portable permutation serves every target. A target with vector
  instructions runs no other path.
