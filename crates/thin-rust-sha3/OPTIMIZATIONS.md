<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-sha3`

The cost of a call is the runs of the permutation Keccak-f\[1600\] that it
needs: one for each rate of message, with the padding, and one for each further
rate of output. See the [README](README.md) for the items.

## Automatic

- Whole blocks are added to the state from where they lie. A partial block is
  added to the state too, so nothing is buffered or copied first.
- The bytes of a part of a lane are gathered in a register and stored once, and
  an `update` of one byte takes a shorter way.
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

These are medians in nanoseconds for one call, with the least and the greatest
of 25 batches in brackets. The build is release for the default `x86-64`
target, set with `RUSTFLAGS="-C target-cpu=x86-64"`. Other work kept the
machine heavily loaded during the run, with a load average above 50 on 32
threads, so the spread is wide.

| Operation | 32 bytes | 136 bytes | 1 KiB | 8 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- |
| `Sha3_256::digest` | 521 (370 to 620) | 1,028 (749 to 1,329) | 3,931 (2,981 to 5,060) | 24,139 (21,760 to 44,095) | 3,924,510 (2,877,831 to 4,696,117) |
| `Sha3_512::digest` | 494 (378 to 625) | 893 (722 to 1,113) | 6,365 (5,285 to 9,084) | 46,449 (39,176 to 68,628) | 5,657,234 (5,116,099 to 7,246,306) |
| `Shake128::digest` | 533 (382 to 609) | 433 (373 to 566) | 3,271 (2,539 to 4,256) | 18,417 (17,009 to 30,783) | 2,290,718 (2,179,176 to 3,291,788) |
| `Shake256::digest` | 486 (370 to 612) | 974 (738 to 1,173) | 3,736 (3,018 to 4,729) | 22,620 (21,280 to 31,666) | 3,495,233 (2,687,346 to 4,871,996) |

The digest rows of the two SHAKE functions write 32 bytes. Reading 3,072 bytes
from a finalized `Shake256` reader takes 22,008 ns in calls of one byte,
9,942 ns in calls of 8 bytes and 10,524 ns in calls of 128 bytes.

A WebAssembly build runs the same code. Run by Node.js 27, `Sha3_256::digest`
takes 586 to 1,130 ns for 32 bytes, 4,883 to 5,446 ns for 1 KiB and 5.1 to
5.3 ms for 1 MiB, in two runs. A caller outside the repository timed them from
JavaScript over 101 batches, startup excluded.

### Against the source of the move

The code comes from the SHA-3 module of PurRDF. One program timed both in 101
alternating pairs of batches. Each figure is the median over the pairs of the
time here divided by the time there, so a figure below 1 is faster here. The
native builds are release for the default `x86-64` target, with thin and with
fat link-time optimization and one code generation unit. The module there
overwrites its state and workspace after use and this crate does not, which is
a part of the difference.

| Operation | Thin, two runs | Fat | WebAssembly, two runs |
| --- | --- | --- | --- |
| SHA3-256 of 32 bytes | 0.95, 0.96 | 0.93 | 0.92, 0.86 |
| SHA3-256 of 136 bytes | 0.96, 0.98 | 0.94 | 0.90, 0.89 |
| SHA3-256 of 1 KiB | 0.97, 0.98 | 0.98 | 0.94, 0.94 |
| SHA3-256 of 1 MiB | 0.98, 0.99 | 0.98 | 0.94, 0.96 |
| SHA3-512 of 64 bytes | 0.92, 0.93 | 0.90 | 0.90, 0.86 |
| SHA3-512 of 1 MiB | 0.99, 0.99 | 0.97 | 0.95, 0.95 |
| SHA3-256, 8 KiB in updates of 1 byte | 1.01, 0.98 | 0.92 | 0.69, 0.70 |
| SHA3-256, 8 KiB in updates of 8 bytes | 1.07, 1.05 | 1.05 | 0.99, 0.98 |
| SHA3-256, 8 KiB in updates of 17 bytes | 1.05, 1.05 | 1.03 | 0.99, 0.99 |
| SHA3-256, 8 KiB in updates of 64 bytes | 0.98, 0.99 | 0.97 | 0.94, 0.93 |
| `SHAKE128`, 34 bytes in and 840 out by 168 | 0.98, 0.98 | 0.96 | 0.92, 0.91 |
| `SHAKE256`, 3,072 bytes out by 1 | 0.97, 0.97 | 0.95 | 0.98, 0.98 |
| `SHAKE128`, 3,072 bytes out by 3 | 0.97, 0.97 | 0.97 | 0.98, 0.96 |
| `SHAKE256`, 3,072 bytes out at once | 0.99, 0.99 | 0.98 | 0.94, 0.95 |
| `SHAKE256`, 128 bytes in and out | 0.93, 0.90 | 0.88 | 0.88, 0.83 |

Updates of 8 and 17 bytes take up to 7% longer in the native builds. The
module there copies them into a block buffer, and this crate adds each one to
the state.

### Machine and command

The machine for x86-64 and WebAssembly is an AMD Ryzen AI Max+ 395 with 93 GiB
of memory, Linux 7.3 and rustc 1.103.0-nightly (47a8f579a), one thread.
Compare the rows of one build with each other, not one build with the next.
Repeat the measurement with the command below.

```sh
make bench CRATE=thin-rust-sha3
```

The benchmark warms up, doubles the calls in a batch until it takes 4 ms and
then times 25 batches.

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for
  each of them.
- A hasher and a sponge hold the state of 200 bytes and one count. A reader
  holds the state and its place in the block.
- The permutation keeps a workspace of 280 bytes on the stack.

## Trade-offs

- A hasher holds no block buffer. That saves up to 168 bytes in each value,
  and short updates of a few bytes each touch the state.
- Nothing is overwritten when a value is dropped. A caller that must erase a
  secret from memory has to choose another implementation.
- The portable permutation serves every target. A target with vector
  instructions runs no other path.
