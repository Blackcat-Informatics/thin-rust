<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-md5`

The cost of a digest is one compression for each block of 64 bytes of the
padded message. See the [README](README.md) for the items.

## Automatic

- Whole blocks are read where they lie. A hasher copies only what does not
  fill a block.
- The table of sines is computed at compile time.
- Every target runs the same code. Each step of a block needs the result of
  the step before, and the crate has no kernel for processor instructions.

## Opt-in

- Hash a message that you hold whole with one call of `digest`.
- Give `update` large parts. Each call has a fixed cost beside the blocks.
- Clone a hasher that has absorbed a common prefix, in place of hashing the
  prefix again.
- Keep one hasher and call `finalize_reset` for one message after another.

## Maximum throughput

The code comes from the MD5 module of PurRDF, and that module is the measure.
One program holds both and times them in 401 alternating pairs of batches, with
the same inputs. The times are medians in nanoseconds for one digest: "there"
is the module of PurRDF and "here" this crate.

| Workload | `x86-64` there | `x86-64` here | `native` there | `native` here | WebAssembly there | WebAssembly here |
| --- | --- | --- | --- | --- | --- | --- |
| Empty | 166 | 156 | 157 | 137 | 137 | 127 |
| 16 bytes | 164 | 158 | 151 | 133 | 131 | 126 |
| 64 bytes | 306 | 298 | 280 | 253 | 267 | 250 |
| 1 KiB | 2,328 | 2,308 | 1,871 | 1,854 | 2,034 | 1,999 |
| 4 KiB | 8,930 | 8,907 | 6,526 | 6,512 | 7,698 | 7,630 |
| 4 KiB in updates of 1 byte | 26,842 | 27,830 | 18,250 | 17,156 | 39,569 | 39,928 |
| 4 KiB in updates of 7 bytes | 11,117 | 10,986 | 7,815 | 7,562 | 16,496 | 16,415 |
| 4 KiB in updates of 64 bytes | 8,992 | 9,087 | 5,995 | 6,008 | 10,084 | 10,073 |
| 4 KiB in updates of 100 bytes | 9,326 | 9,435 | 6,223 | 6,248 | 10,741 | 10,705 |

The next table gives the time and the retired instructions here divided by
those there, so a figure below 1 is less here. A time ratio is the median over
the pairs, and each of its cells has two runs.

| Workload | `x86-64` time | `native` time | WebAssembly time | `x86-64` instructions | `native` instructions | WebAssembly instructions |
| --- | --- | --- | --- | --- | --- | --- |
| Empty | 0.94, 0.94 | 0.87, 0.87 | 0.94, 0.94 | 0.953 | 0.956 | 0.982 |
| 16 bytes | 0.96, 0.96 | 0.88, 0.88 | 0.96, 0.95 | 0.953 | 0.956 | 0.988 |
| 64 bytes | 0.97, 0.98 | 0.90, 0.90 | 0.94, 0.94 | 0.975 | 0.977 | 0.994 |
| 1 KiB | 0.99, 0.99 | 0.99, 0.99 | 0.99, 0.99 | 0.997 | 0.997 | 0.999 |
| 4 KiB | 1.00, 1.00 | 1.00, 1.00 | 1.00, 1.00 | 0.999 | 0.999 | 0.998 |
| 4 KiB in updates of 1 byte | 0.97, 0.98 | 0.92, 0.94 | 0.99, 1.01 | 0.952 | 0.953 | 1.015 |
| 4 KiB in updates of 7 bytes | 1.00, 1.00 | 0.98, 0.97 | 0.99, 1.00 | 0.977 | 0.977 | 1.008 |
| 4 KiB in updates of 64 bytes | 1.01, 1.01 | 1.00, 1.00 | 1.00, 1.00 | 1.003 | 1.005 | 1.003 |
| 4 KiB in updates of 100 bytes | 1.01, 1.01 | 1.00, 1.00 | 1.00, 1.00 | 0.998 | 0.999 | 1.004 |

A digest in one call takes no more instructions here than there on any of the
three targets. Updates of 64 bytes retire up to 0.5% more in the native builds,
two instructions for each update on `x86-64` and three on `native`. The refusal
of a block that the bytes held already fill, which `thin-rust-block` checks in
every build profile, causes the two: with that check for debug builds alone,
the `x86-64` ratios of all streamed workloads are 1.000. The third instruction
on `native` has no proved cause.

In WebAssembly the streamed workloads retire 0.3% to 1.5% more, which is two
instructions for each update of 1 byte. The same check is not the cause for
short updates: with it for debug builds alone the ratio for 1 byte is 1.036. The
machine code that Node.js makes of the two loops is a likely cause, which is not
proved. The times of these workloads are 0.99 to 1.01.

The `x86-64` times of updates of 64 and 100 bytes lie up to 1.2% above the
module of PurRDF, the second with fewer instructions. In a build with every
function on a 64-byte boundary they gave 1.00 to 1.01, so code placement is a
likely cause of the rest, which is not proved. On this machine the times do not
resolve a difference of one percent.

The instructions are those of `perf stat`. A WebAssembly count is that of
Node.js with the code compiled once by the optimizing compiler on one thread.
Each count is the difference between a run and a run with half as many calls.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory,
Linux 7.3, rustc 1.103.0-nightly (47a8f579a) and Node.js 27 for WebAssembly.
Other work loaded the machine heavily, with a load average of 33 to 38, so the
times are higher and more scattered than on a quiet machine. The builds are
release with full link-time optimization and one code generation unit. The
native forms set `-C target-cpu=x86-64` and `-C target-cpu=native`.

The benchmark of the crate times this crate alone.

```sh
make bench CRATE=thin-rust-md5
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for
  each of them.
- A hasher holds its state of 16 bytes, one partial block and two counts.

## Trade-offs

- MD5 is broken for security. No speed makes it fit for data that someone else
  chooses.
- Dropping a hasher overwrites its message bytes, which costs a fill of the
  buffer.
- `update` checks the bytes held on each call, so many short updates cost more
  than one long one.
