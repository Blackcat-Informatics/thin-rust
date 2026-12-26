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
| `Sha3_256`, 32 bytes | 550 | 580 | 560 | 580 | 563 | 534 |
| `Sha3_256`, 136 bytes | 2,686 | 2,777 | 857 | 875 | 1,242 | 1,203 |
| `Sha3_256`, 1 KiB | 4,538 | 4,697 | 3,273 | 3,363 | 4,272 | 4,309 |
| `Sha3_256`, 1 MiB | 5,065,752 | 5,524,309 | 3,178,837 | 3,125,939 | 4,762,780 | 4,798,940 |
| `Sha3_512`, 64 bytes | 630 | 639 | 426 | 417 | 672 | 680 |
| `Sha3_512`, 1 MiB | 8,288,168 | 8,520,170 | 5,911,698 | 5,904,707 | 8,757,854 | 8,892,589 |
| `Sha3_256`, 8 KiB in updates of 1 byte | 79,617 | 79,928 | 60,024 | 60,750 | 112,148 | 112,090 |
| `Sha3_256`, 8 KiB in updates of 8 bytes | 39,171 | 40,106 | 29,878 | 30,025 | 44,929 | 45,208 |
| `Sha3_256`, 8 KiB in updates of 17 bytes | 34,417 | 35,568 | 27,649 | 27,742 | 42,218 | 41,405 |
| `Sha3_256`, 8 KiB in updates of 64 bytes | 32,429 | 33,801 | 29,169 | 29,250 | 40,600 | 40,854 |
| `Shake128`, 34 bytes in and 840 out by 168 | 2,583 | 2,682 | 2,087 | 2,057 | 2,282 | 2,334 |
| `Shake256`, 3,072 bytes out by 1 | 28,187 | 28,527 | 24,098 | 23,982 | 36,272 | 35,020 |
| `Shake128`, 3,072 bytes out by 3 | 16,721 | 17,321 | 11,128 | 11,245 | 20,936 | 21,412 |
| `Shake256`, 3,072 bytes out by 8 | 13,890 | 14,260 | 8,617 | 8,506 | 17,022 | 17,204 |
| `Shake256`, 3,072 bytes out at once | 11,745 | 12,150 | 8,029 | 7,984 | 14,892 | 14,790 |
| `Shake256`, 128 bytes in and out | 561 | 582 | 367 | 362 | 750 | 752 |

The next table gives the time and the retired instructions here divided by
those there, so a figure below 1 is less here. A time ratio is the median over
the pairs, and each of its cells has two runs.

| Workload | `x86-64` time | `native` time | WebAssembly time | `x86-64` instructions | `native` instructions |
| --- | --- | --- | --- | --- | --- |
| `Sha3_256`, 32 bytes | 1.03, 1.05 | 0.95, 1.03 | 0.87, 0.99 | 1.00 | 0.99 |
| `Sha3_256`, 136 bytes | 1.01, 1.03 | 0.96, 1.01 | 1.00, 0.98 | 1.00 | 0.99 |
| `Sha3_256`, 1 KiB | 1.01, 1.03 | 0.98, 1.02 | 1.00, 1.00 | 1.00 | 1.00 |
| `Sha3_256`, 1 MiB | 1.02, 1.06 | 0.98, 1.00 | 1.03, 0.98 | 1.00 | 1.00 |
| `Sha3_512`, 64 bytes | 0.99, 1.00 | 0.92, 0.98 | 0.97, 0.99 | 0.99 | 0.99 |
| `Sha3_512`, 1 MiB | 1.01, 1.03 | 0.94, 1.00 | 0.96, 1.00 | 1.00 | 1.00 |
| `Sha3_256`, 8 KiB in updates of 1 byte | 1.00, 1.01 | 0.99, 1.02 | 1.00, 1.02 | 0.98 | 0.99 |
| `Sha3_256`, 8 KiB in updates of 8 bytes | 1.02, 1.02 | 0.98, 0.99 | 1.03, 1.01 | 0.99 | 1.00 |
| `Sha3_256`, 8 KiB in updates of 17 bytes | 1.04, 1.04 | 0.96, 0.99 | 1.02, 1.01 | 1.00 | 1.00 |
| `Sha3_256`, 8 KiB in updates of 64 bytes | 1.04, 1.04 | 0.97, 0.99 | 0.98, 1.01 | 1.00 | 1.00 |
| `Shake128`, 34 bytes in and 840 out by 168 | 1.03, 1.03 | 0.97, 0.99 | 1.00, 1.00 | 1.00 | 1.00 |
| `Shake256`, 3,072 bytes out by 1 | 1.01, 1.01 | 0.99, 0.99 | 0.99, 0.97 | 1.00 | 1.00 |
| `Shake128`, 3,072 bytes out by 3 | 1.01, 1.02 | 0.99, 1.00 | 1.02, 1.01 | 1.00 | 0.99 |
| `Shake256`, 3,072 bytes out by 8 | 1.02, 1.03 | 0.99, 0.98 | 1.00, 1.01 | 1.00 | 1.00 |
| `Shake256`, 3,072 bytes out at once | 1.04, 1.05 | 0.99, 0.99 | 1.01, 1.00 | 1.00 | 1.00 |
| `Shake256`, 128 bytes in and out | 0.99, 1.03 | 0.98, 0.97 | 1.00, 1.00 | 0.99 | 0.99 |

No workload retires more instructions here than there, within 0.1%, so a time
ratio above 1 comes with no added instructions. The two permutations have the
same mix of instructions and start at different offsets from a 64-byte
boundary. A further `x86-64` build with every function on such a boundary gave
cycle ratios for the two 1 MiB digests on both sides of 1. On this machine the
times do not resolve a difference of a few percent.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory,
Linux 7.3, rustc 1.103.0-nightly (47a8f579a) and Node.js 27 for WebAssembly.
The times in the first table are those of the second run. Other work loaded the
machine heavily, with a load average from 85 to 107, so the times are higher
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
