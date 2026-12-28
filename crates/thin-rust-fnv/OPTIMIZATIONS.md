<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-fnv`

The cost of a hash is one exclusive or and one multiplication for each byte.
Each byte waits for the result of the one before. See the
[README](README.md) for the items.

## Resources

Compute known names at compile time. Fold runtime fragments into an eight-byte
state without allocating. Compare names to resolve collisions.

## Automatic

- The state is a plain `u64` in a register. Nothing is buffered, so a hash in
  parts costs what the whole costs.
- There is no end step, and a short text pays for its bytes alone.

## Opt-in

Use `fold_parts` for fragments of one name and `fold_many` for several
names with a shared prefix. Reusing a 12-byte prefix for eight names
saves 84 byte steps. Both operations need only the input and final slots.
Four adjacent equal lengths let the batch advance independent states
together. Unequal lengths and the tail use the scalar fold.

A local comparison uses eight 32-byte suffixes and a second set of
lengths 0, 1, 3, 6, 12, 24, 48 and 96. On x86-64 Linux with a Ryzen AI
Max+ 395 and Rust `1.103.0-nightly` (`47a8f579a`, optimization level 3),
one thread runs seven batches of 5,000 calls after two warm-ups. Medians
in ns per eight names with ranges follow. Inputs and outputs pass through
`black_box`. The scalar caller maps `fold` over a fixed array.

| Suffix lengths | Scalar caller | `fold_many` |
| --- | --- | --- |
| Equal | 139.9 (138.9–145.0) | 84.5 (84.0–87.4) |
| Unequal | 158.4 (155.8–199.1) | 172.4 (171.3–194.7) |

The batch function occupies 785 bytes of machine code in this executable.
Interleaving even the common portion of unequal groups raises that to
1,933 bytes in the trial. The unequal ranges overlap under shared load.
Keep the scalar operation available for independent lengths.

- Hash a name that the source knows in a constant. The program then holds the
  number and spends no time on it.
- Keep the state after a common prefix and `fold` each rest from it.

## Maximum throughput

These are medians in nanoseconds for one call of `fnv1a64`, with the least and
the greatest of 25 batches in brackets. The builds are release for the default
`x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`, and for the
machine's own processor, `target-cpu=native`.

| Input | `x86-64` | `native` |
| --- | --- | --- |
| 1 byte | 1.2 (1.1 to 2.0) | 1.9 (1.3 to 2.5) |
| 4 bytes | 1.7 (1.7 to 2.8) | 4.1 (2.4 to 4.8) |
| 8 bytes | 3.2 (2.9 to 5.0) | 3.2 (2.7 to 4.8) |
| 16 bytes | 9.3 (6.9 to 14.5) | 9.4 (6.2 to 11.4) |
| 32 bytes | 21.4 (18.1 to 40.4) | 20.8 (16.8 to 33.9) |
| 64 bytes | 64.7 (48.8 to 80.8) | 75.0 (46.5 to 100.6) |
| 256 bytes | 326.2 (303.0 to 357.1) | 339.1 (304.7 to 419.6) |
| 1 KiB | 1,373.9 (1,346.4 to 1,437.1) | 1,362.3 (1,323.5 to 1,742.5) |
| 1 MiB | 1,446,550.2 (1,414,526.2 to 1,599,555.8) | 1,436,580.8 (1,398,949.2 to 1,576,664.0) |

The next table is a WebAssembly build run by Node.js 27. A caller outside the
repository timed it from JavaScript over 25 batches, startup excluded.

| Input | WebAssembly |
| --- | --- |
| 8 bytes | 4.0 (3.8 to 7.2) |
| 64 bytes | 77.2 (51.6 to 104.4) |
| 1 KiB | 1,393.6 (1,352.4 to 1,439.3) |
| 1 MiB | 1,465,782.0 (1,434,605.5 to 1,612,047.8) |

The definition allows no step to start before the last one ends, so neither
vectors nor a wider processor shorten a long input. The crate has one safe
path and no kernel for a processor. Use `thin-rust-xxh64` for long inputs where
no format asks for FNV-1a. On this machine it is the faster one from about 32
bytes on.

### Against the source of the move

The code comes from the `fnv` module of PurRDF at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`, and
its loop is unchanged. One program holds that file
without a change beside this crate, so one compiler with the same flags builds
both. Its lock file names no outside package. It timed both in 101 alternating
pairs of batches. The median over the
pairs of the time here divided by the time there is between 0.98 and 1.01 from
8 bytes to 1 MiB, but for one of the four runs at 8 bytes with 0.965. At one
byte it is between 0.93 and 1.01.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3 and
rustc 1.103.0-nightly (47a8f579a) with LLVM 23.1.8 and Cargo 1.103.0-nightly
(27b02cce6), one thread. The lock file is the one of this workspace and names no
outside package. The size of a program and the time to compile it were not
measured. Other work kept the machine busy
during the runs, which widens the spread. Compare the rows of one build with
each other, not one build with the next. Repeat the measurement with the
command below.

```sh
make bench CRATE=thin-rust-fnv
```

## Minimum memory

No operation allocates, and `tests/allocations.rs` holds the count at zero. The
state is eight bytes.

## Trade-offs

- Two texts with one hash are easy to find. Compare the texts after a match
  that matters.
- The low bits of the result depend on the low bits of the bytes alone. A table
  that takes few bits spreads better on the high ones, or after
  `splitmix64_finalize` from `thin-rust-mix`.
- `fold` marks no boundary between two parts. A separator byte or a length
  costs one step or eight and keeps sequences apart.
