<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-sha3`

The cost of a call is the runs of the permutation Keccak-f\[1600\] that it
needs: one for each rate of message, with the padding, and one for each further
rate of output. See the [README](README.md) for the items.

## Resources

Reuse inline storage after finalization. Keep one SHAKE reader across short
requests and fill the requested slice without allocating.

## Automatic

- Whole blocks are added to the state from where they lie. The bytes of an
  incomplete block are copied into a buffer and added when it is full.
- Direct SHAKE output and the reader share the same extraction loop.
  Both write whole lanes into the output. Eight bytes starting at a lane
  boundary take one copy.
- The round constants, rotation offsets and lane permutation are computed at
  compile time, so that the permutation has no table to load.
- Every target runs the same code. The crate has no unsafe code and no kernel
  for processor instructions.

## Opt-in

- Hash a message that you hold whole with one call of `digest`.
- For repeated messages, call `Sha3::finalize_reset` to take the digest
  or `Shake::finalize_into_reset` to fill a slice and start again.
- Choose the function by its rate where the format leaves the choice open. A
  higher rate takes in more message for each run: `Sha3_224` more than
  `Sha3_512`, and `Shake128` more than `Shake256`.
- Read output in the pieces that you use. A read does not allocate, and the
  bytes are the same for every size.
- Clone a hasher, a sponge or a reader that has done a common part, in place
  of doing it again.

## Maximum throughput

The throughput comparison covers version 0.1.0. The code comes from the
SHA-3 module of PurRDF, and that module is the measure.
One program holds both and times them in 101 alternating pairs of batches, with
the same inputs. Both overwrite their state, buffer and workspace after use.
The times are medians in nanoseconds for one call: "there" is the module of
PurRDF and "here" this crate.

| Workload | `x86-64` there | `x86-64` here | `native` there | `native` here | WebAssembly there | WebAssembly here |
| --- | --- | --- | --- | --- | --- | --- |
| `Sha3_256`, 32 bytes | 530 | 540 | 440 | 450 | 639 | 628 |
| `Sha3_256`, 136 bytes | 1,046 | 1,040 | 850 | 850 | 1,271 | 1,213 |
| `Sha3_256`, 1 KiB | 4,086 | 4,083 | 3,128 | 3,096 | 4,454 | 4,552 |
| `Sha3_256`, 1 MiB | 3,800,154 | 3,762,775 | 3,293,809 | 3,295,589 | 4,295,429 | 4,205,941 |
| `Sha3_512`, 64 bytes | 539 | 539 | 441 | 422 | 643 | 622 |
| `Sha3_512`, 1 MiB | 6,991,546 | 7,090,513 | 6,115,693 | 6,059,084 | 8,078,364 | 7,849,810 |
| `Sha3_256`, 8 KiB in updates of 1 byte | 74,050 | 69,227 | 58,472 | 57,162 | 111,783 | 106,794 |
| `Sha3_256`, 8 KiB in updates of 8 bytes | 36,174 | 35,420 | 30,441 | 30,184 | 43,954 | 45,362 |
| `Sha3_256`, 8 KiB in updates of 17 bytes | 34,552 | 34,129 | 28,896 | 28,365 | 39,408 | 41,009 |
| `Sha3_256`, 8 KiB in updates of 64 bytes | 32,796 | 32,873 | 25,498 | 25,041 | 35,506 | 35,593 |
| `Shake128`, 34 bytes in and 840 out by 168 | 2,632 | 2,602 | 2,219 | 2,184 | 3,031 | 3,029 |
| `Shake256`, 3,072 bytes out by 1 | 27,769 | 26,413 | 23,600 | 23,062 | 32,142 | 31,073 |
| `Shake128`, 3,072 bytes out by 3 | 15,844 | 16,415 | 12,747 | 12,557 | 20,034 | 20,048 |
| `Shake256`, 3,072 bytes out by 8 | 13,129 | 13,162 | 10,627 | 10,454 | 14,524 | 14,658 |
| `Shake256`, 3,072 bytes out at once | 11,221 | 11,264 | 9,388 | 9,281 | 12,892 | 13,065 |
| `Shake256`, 128 bytes in and out | 540 | 524 | 428 | 431 | 646 | 642 |

The next table gives the time and the retired instructions here divided by
those there, so a figure below 1 is less here. A time ratio is the median over
the pairs, and each of its cells has two runs.

| Workload | `x86-64` time | `native` time | WebAssembly time | `x86-64` instructions | `native` instructions | WebAssembly instructions |
| --- | --- | --- | --- | --- | --- | --- |
| `Sha3_256`, 32 bytes | 1.02, 1.05 | 1.05, 1.02 | 0.98, 0.98 | 0.997 | 0.991 | 1.004 |
| `Sha3_256`, 136 bytes | 1.01, 1.01 | 1.00, 1.00 | 0.99, 0.98 | 0.998 | 0.995 | 1.002 |
| `Sha3_256`, 1 KiB | 1.00, 1.00 | 1.00, 1.00 | 0.98, 0.99 | 1.000 | 0.998 | 1.000 |
| `Sha3_256`, 1 MiB | 0.99, 0.99 | 0.99, 0.98 | 1.00, 1.00 | 1.001 | 1.000 | 1.000 |
| `Sha3_512`, 64 bytes | 0.99, 0.99 | 0.97, 0.96 | 1.00, 0.96 | 0.993 | 0.987 | 1.000 |
| `Sha3_512`, 1 MiB | 1.00, 0.98 | 1.00, 1.00 | 1.02, 1.01 | 1.000 | 1.000 | 1.000 |
| `Sha3_256`, 8 KiB in updates of 1 byte | 0.94, 0.95 | 1.00, 0.99 | 1.01, 1.01 | 0.940 | 0.942 | 0.946 |
| `Sha3_256`, 8 KiB in updates of 8 bytes | 0.99, 0.98 | 1.00, 0.99 | 1.03, 1.02 | 0.987 | 0.984 | 0.985 |
| `Sha3_256`, 8 KiB in updates of 17 bytes | 1.00, 0.99 | 0.99, 0.99 | 1.01, 1.02 | 0.994 | 0.992 | 0.994 |
| `Sha3_256`, 8 KiB in updates of 64 bytes | 1.00, 1.00 | 0.99, 1.00 | 1.00, 1.00 | 0.998 | 0.997 | 1.001 |
| `Shake128`, 34 bytes in and 840 out by 168 | 1.00, 0.99 | 1.05, 0.99 | 1.01, 0.98 | 0.998 | 0.998 | 1.001 |
| `Shake256`, 3,072 bytes out by 1 | 0.94, 0.94 | 0.98, 0.99 | 0.99, 0.99 | 1.000 | 1.000 | 1.000 |
| `Shake128`, 3,072 bytes out by 3 | 1.04, 1.04 | 0.99, 0.99 | 1.01, 1.00 | 1.000 | 0.993 | 1.000 |
| `Shake256`, 3,072 bytes out by 8 | 0.99, 1.00 | 0.99, 0.97 | 0.99, 1.00 | 0.999 | 0.999 | 1.000 |
| `Shake256`, 3,072 bytes out at once | 1.01, 1.01 | 1.00, 1.00 | 1.00, 1.00 | 0.999 | 0.999 | 1.000 |
| `Shake256`, 128 bytes in and out | 0.99, 0.98 | 1.04, 0.99 | 0.98, 0.98 | 0.992 | 0.991 | 0.996 |

The native builds retire no more instructions here than there on any workload,
within 0.1%. The WebAssembly build retires at most 0.4% more, on a 32-byte
digest, and no more than 0.2% more on any other workload. A time ratio above 1
in a native column therefore comes with no added instructions. Code placement
and load are likely causes, which is not proved. In three further `native`
runs, a 32-byte digest gave 1.02 to 1.06, and 1.00 to 1.03 in a build with
every function on a 64-byte boundary. `Shake128` with 34 bytes in gave 0.99 to
1.04, and 0.98 to 1.00 in that build. On this machine the times do not resolve
a difference of a few percent.

The instructions are those of `perf stat`. A WebAssembly count is that of
Node.js with the code compiled once by the optimizing compiler on one thread,
taken as the difference between a run and a run with half as many calls.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory,
Linux 7.3, rustc 1.103.0-nightly (47a8f579a) and Node.js 27 for WebAssembly.
The times in the first table are those of the second run. Other work loaded the
machine heavily, with a load average from 43 to 49, so the times are higher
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
- Each absorbing value holds 200 bytes of lanes, one count and a buffer of
  144 bytes for SHA-3 or 168 for SHAKE. A reader holds the lanes and its
  place in the block.
- The permutation keeps a workspace of 280 bytes on the stack.

### State and copies

On the machine above, a single native caller built with
`rustc --edition=2024 -Copt-level=3` for the default x86-64 target gives
these `size_of` results in bytes. The comparison uses 0.1.0 at `5795849`
and 0.1.1 with the same `thin-rust-block` 0.1.1.

| Type | 0.1.0 | 0.1.1 |
| --- | ---: | ---: |
| `Sha3_224` and `Sha3_512` | 376 | 352 |
| `Shake256` | 376 | 376 |
| `ShakeReader<256>` | 208 | 208 |

Compile a library function taking `data: &[u8]` and `out: &mut [u8]` that
only calls `Shake256::digest(data, out)` with `--emit=llvm-ir`. In this
build 0.1.0 has fixed copies of the sponge, lanes and reader of 376, 200
and 208 bytes. In 0.1.1 all three are absent. Copies into the caller's
output remain. The generated code depends on compiler and linking options.
This comparison gives no timing estimate.

For a separate caller of `Sha3_256::digest` on the same target,
`rustc 1.103.0-nightly (47a8f579a)` at optimization level 3 emits one
352-byte state when the method calls `finalize_reset`. Calling the
consuming `finalize` instead emits a second state and a 352-byte copy
in the optimized LLVM output. The stack pointer adjustments are 408 and
760 bytes respectively. They exclude saved registers and callees.

A `thin-rust-alloc-probe` current-thread window around that call with
`b"abc"` and a 299-byte array observes zero allocation calls and zero
requested, retained and peak working bytes in both builds.

## Trade-offs

- Sharing a buffer width within each family keeps the same generic types
  and bounds. A `Sha3_512` hasher uses 72 of its 144 buffer bytes. The
  buffer keeps a short `update` to one copy, where adding each part to the
  state where it arrives costs a shift across lanes for each call.
- Overwriting costs a fill of the workspace for each run of the permutation, a
  fill of the buffer for each block that passed through it, and fills of the
  state and the buffer at the end.
- The portable permutation serves every target. A target with vector
  instructions runs no other path.
