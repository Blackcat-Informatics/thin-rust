<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-mix`

Each draw uses a few arithmetic instructions on one word. See the
[README](README.md) for the items.

## Resources

Partition one reproducible stream by draw number. Fill caller slices from an
eight-byte state without allocation.

## Automatic

- The state of `splitmix64_next` is a counter, so one draw need not wait for the
  mixing of the last. The processor overlaps the draws of a loop, and the
  compiler can put several in one vector.
- The scalar and indexed draws can be evaluated at compile time.

## Opt-in

Use `splitmix64_at(seed, index)` for a position in the counter stream.
The work is constant even at the last index. The distinct single-word
mapping `splitmix64_step(index)` uses the index itself as its input.
Use `fill_splitmix64`, `fill_signed_unit` or `fill_signed_unit_nonzero`
for contiguous output. Direct floating point output saves eight bytes of
temporary word storage per draw when replacing a staged word array.
The fills have the same sequence and storage cost as a scalar loop
writing directly into the final slice.

- Draw a word for an index with `splitmix64_step`. The words can then be made
  in any order and by several workers.
- Split one stream among workers: start each at the seed plus a multiple of
  `GOLDEN_GAMMA`.
- Build for a processor with AVX-512 where a loop mixes many words. The
  compiler then uses its vector multiplication.

## Maximum throughput

These are medians in nanoseconds for one draw, or for one word of a block that
is mixed in place, with the least and the greatest of 25 batches in brackets.
The builds are release for the default `x86-64` target, set with
`RUSTFLAGS="-C target-cpu=x86-64"`, and for the machine's own processor,
`target-cpu=native`.

| Function | `x86-64` | `native` |
| --- | --- | --- |
| `splitmix64_finalize` | 1.18 (1.16 to 1.38) | 0.12 (0.12 to 0.15) |
| `splitmix64_next` | 1.37 (1.34 to 1.48) | 0.13 (0.12 to 0.15) |
| `splitmix64_step` | 4.43 (4.38 to 4.55) | 4.50 (4.34 to 5.15) |
| `lcg64_next` | 1.36 (1.34 to 1.69) | 1.43 (1.34 to 3.97) |
| `signed_unit_next` | 1.59 (1.08 to 1.74) | 1.43 (1.25 to 1.60) |
| `signed_unit_step` | 4.41 (4.35 to 4.54) | 4.51 (4.40 to 4.72) |

The next table is a WebAssembly build run by Node.js 27. A caller outside the
repository timed it from JavaScript over 25 batches of 1,024 draws, startup
excluded.

| Function | WebAssembly |
| --- | --- |
| `splitmix64_next` | 1.11 (0.94 to 1.45) |
| `splitmix64_step` | 4.47 (4.43 to 4.97) |
| `lcg64_next` | 0.42 (0.41 to 0.46) |
| `signed_unit_next` | 1.60 (1.31 to 1.98) |

The compiler makes the vector code of the `native` build from the safe source,
so the crate has no kernel for a processor.

### Against the source of the move

The code comes from the `mix` module of PurRDF at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`. One program holds that file
without a change beside this crate, so one compiler with the same flags builds
both. Its lock file names no outside package. It timed both in 101 alternating
pairs of batches of 1,024 draws. This is the median over the pairs
of the time here divided by the time there, in two runs of the program for each
build.

| Function | `x86-64` | `native` |
| --- | --- | --- |
| `splitmix64_finalize` | 1.001 and 1.003 | 1.001 and 1.003 |
| `splitmix64_next` | 0.999 and 1.015 | 0.999 and 0.994 |
| `splitmix64_step` | 1.001 and 1.001 | 1.000 and 0.999 |
| `lcg64_next` | 0.998 and 1.000 | 0.999 and 1.003 |
| `signed_unit_next` | 0.216 and 0.220 | 1.006 and 0.980 |
| `signed_unit_step` | 0.631 and 0.629 | 1.001 and 1.000 |

The integer functions are unchanged. `signed_unit` uses one product and one
difference, neither of which rounds, in place of a fused operation. The `x86-64`
target has no instruction for that operation and calls a function for it.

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
make bench CRATE=thin-rust-mix
```

## Minimum memory

No operation allocates, and `tests/allocations.rs` holds the count at zero. A
state is eight bytes.

## Trade-offs

- `splitmix64_step` fed its own output waits for each draw, so it takes about
  three times as long as `splitmix64_next` or more. Use it for a stream only where
  stored data was made that way.
- `lcg64_next` has the shortest step and the weakest low bits. A caller that
  takes a small range from it takes the high bits.
- `signed_unit` keeps 53 of the 64 bits. Zero is one of its 2^53 results, and
  the `nonzero` forms replace it at the cost of one comparison.
