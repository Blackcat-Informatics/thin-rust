<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-md5`

The cost of a digest is one compression for each block of 64 bytes of the
padded message. See the [README](README.md) for the items.

## Resources

Check legacy records with `digest_parts`. Borrow each fragment and keep one
partial block without allocating.

## Automatic

- Whole blocks are read where they lie. A hasher copies only what does not
  fill a block.
- `finalize_reset` restores the four initial words and length after the
  last compression clears the block. Resetting an unfinished message still
  wipes the block.
- The table of sines is computed at compile time.
- Every target runs the same code. Each step of a block needs the result of
  the step before, and the crate has no kernel for processor instructions.

## Opt-in

- Hash a message that you hold whole with one call of `digest`.
- Supply an iterator of borrowed fragments to `digest_parts`. An empty part
  adds no bytes, and an empty iterator gives the empty message.
- Give `update` large parts. Each call has a fixed cost beside the blocks.
- Clone a hasher that has absorbed a common prefix, in place of hashing the
  prefix again.
- Keep one hasher and call `finalize_reset` for one message after another.

## Maximum throughput

### Reusing a hasher

In 0.1.1, hashing 32 copies of `0x5a` takes 177 ns with a fresh `digest`
(154 to 185) and 164 ns with `update` and `finalize_reset` (152 to 180).
These are medians with the least and greatest of 25 alternating pairs of
8,192 calls after five warm-ups. The ranges overlap. One thread runs with
`black_box` on inputs and results on a shared AMD Ryzen AI Max+ 395 with
93 GiB, x86-64 Linux 7.3 and rustc 1.103.0-nightly (`47a8f579a`, `-O`,
default target features).

The same compiler emits one 64-byte clear in the optimized LLVM output of
`finalize_reset`. In 0.1.0 it emits two for the old buffer and initializes
a replacement. A trial `finalize_with(last)` method that consumes the hasher
compiled to a tail call to the equivalent `update` and `finalize` caller.
Use those two calls when a final fragment arrives.

### Single messages and streams

The code comes from the MD5 module of PurRDF, and that module is the measure:
"there" is that module and "here" this crate. The figures belong to the three
programs below and carry over to no other program without a measurement.

Each program holds both sides. The module of PurRDF is built from its source as
a crate of its own, and both crates are path dependencies of the program. One
loop for each side, which is never inlined into its caller, makes one digest
for each turn. The input and the digest go through `black_box`. The length of
the message is known at run time alone.

| Program | Message | Digests | Bytes for each `update` |
| --- | --- | --- | --- |
| First | On the heap | Dropped | A value at run time |
| Second | In a static | Folded into one word | A value at run time |
| Third | In a static | Folded into one word | A constant of the build |

The builds are release with `opt-level = 3`, full link-time optimization and one
code generation unit. The native forms set `-C target-cpu=x86-64` and
`-C target-cpu=native`. WebAssembly is `wasm32-unknown-unknown`, run by the
Node.js that reports `v27.0.0-alpha.0.5.0`.

### Time

These are medians in nanoseconds for one digest in the first program, from 401
alternating pairs of batches on the same inputs. WebAssembly ran with
`--no-liftoff`.

| Workload | `x86-64` there | `x86-64` here | `native` there | `native` here | WebAssembly there | WebAssembly here |
| --- | --- | --- | --- | --- | --- | --- |
| Empty | 169 | 158 | 150 | 132 | 202 | 190 |
| 16 bytes | 160 | 154 | 138 | 125 | 200 | 192 |
| 64 bytes | 302 | 295 | 252 | 239 | 356 | 339 |
| 1 KiB | 2,354 | 2,338 | 2,001 | 1,970 | 2,809 | 2,793 |
| 4 KiB | 8,688 | 8,675 | 7,832 | 7,802 | 10,623 | 10,703 |
| 4 KiB in updates of 1 byte | 25,965 | 25,788 | 24,299 | 25,599 | 36,481 | 32,569 |
| 4 KiB in updates of 7 bytes | 10,414 | 10,413 | 8,578 | 8,539 | 17,265 | 16,655 |
| 4 KiB in updates of 64 bytes | 9,087 | 9,089 | 7,894 | 7,886 | 10,998 | 10,916 |
| 4 KiB in updates of 100 bytes | 9,242 | 9,286 | 8,106 | 8,109 | 11,009 | 10,906 |

The next table gives the time here divided by the time there, so a figure below
1 is less here. Each figure is a median over 401 pairs, and each cell is the
range of these medians over the three programs, with two runs of each or more.
A median over pairs can differ from the quotient of two medians in the table
above. WebAssembly ran with `--no-liftoff` in some runs and with no flag in
others.

| Workload | `x86-64` | `native` | WebAssembly |
| --- | --- | --- | --- |
| Empty | 0.93 to 0.94 | 0.87 to 0.90 | 0.89 to 0.95 |
| 16 bytes | 0.92 to 0.95 | 0.87 to 0.91 | 0.92 to 0.96 |
| 64 bytes | 0.96 to 0.97 | 0.90 to 0.95 | 0.93 to 0.96 |
| 1 KiB | 0.99 | 0.98 to 0.99 | 0.99 to 1.00 |
| 4 KiB | 1.00 | 1.00 | 1.00 |
| 4 KiB in updates of 1 byte | 0.97 to 1.00 | 0.91 to 1.06 | 0.47 to 0.97 |
| 4 KiB in updates of 7 bytes | 0.99 to 1.01 | 0.98 to 1.00 | 0.87 to 0.97 |
| 4 KiB in updates of 64 bytes | 1.00 to 1.01 | 1.00 | 0.98 to 1.00 |
| 4 KiB in updates of 100 bytes | 1.00 to 1.01 | 1.00 | 0.99 to 1.00 |

By these ratios, one digest in one call takes at most 0.2% more time here than
there on each of the three targets, and 6% to 13% less for an empty message on
the native builds. Streamed work takes at most 1.5% more, with one exception,
updates of 1 byte on `native`:

- In the third program they take 3% to 6% more time here, in each of seven
  runs, with 0.2% fewer instructions.
- In the first and second programs the ratio is 0.91 to 1.01. The run of the
  first table gave 1.01 as the median over pairs, while its two medians differ
  by 5%, so the times of this workload scatter widely.

No cause of this loss is proved.

### Instructions

These are the retired instructions here divided by those there, counted with
`perf stat -e instructions:u` as the difference between a run and a run with
half as many digests, with the median of three. A range covers the programs that
its column names. The WebAssembly counts use the flags `--single-threaded
--no-liftoff --no-wasm-tier-up --no-wasm-dynamic-tiering`, and those of the last
column `--no-wasm-inlining` as well.

| Workload | `x86-64`, all three | `native`, all three | WebAssembly, first and second | WebAssembly, third | WebAssembly without inlining, all three |
| --- | --- | --- | --- | --- | --- |
| Empty | 0.953 to 0.957 | 0.956 to 0.959 | 0.968 to 0.974 | 0.966 | 0.946 to 0.977 |
| 16 bytes | 0.953 to 0.957 | 0.956 to 0.959 | 0.955 to 0.976 | 0.955 | 0.964 to 0.969 |
| 64 bytes | 0.975 to 0.977 | 0.977 to 0.979 | 0.990 to 0.995 | 0.980 | 0.981 to 0.985 |
| 1 KiB | 0.997 | 0.997 | 1.017 to 1.023 | 0.993 | 0.998 to 0.999 |
| 4 KiB | 0.999 | 0.999 | 1.017 to 1.020 | 1.000 | 0.999 to 1.003 |
| 4 KiB in updates of 1 byte | 0.950 to 0.999 | 0.951 to 0.998 | 0.894 to 0.911 | 0.426 | 0.371 to 0.806 |
| 4 KiB in updates of 7 bytes | 0.976 to 0.977 | 0.976 to 0.977 | 0.948 to 0.955 | 0.970 | 0.883 to 0.900 |
| 4 KiB in updates of 64 bytes | 1.000 to 1.003 | 1.002 to 1.005 | 0.991 to 0.992 | 1.016 | 0.985 to 0.987 |
| 4 KiB in updates of 100 bytes | 0.998 | 0.999 | 0.988 to 0.991 | 1.022 | 0.989 to 0.991 |

The native builds retire fewer instructions here on every workload but updates
of 64 bytes. There the first program retires up to 0.5% more, and the second and
third up to 0.2% more.

WebAssembly depends on the program and on the flags of the engine. One call on
1 KiB or 4 KiB retires 1.7% to 2.3% more instructions here in the first and
second programs. It retires no more in the third, and at most 0.3% more in any
of them without the inlining of the engine. The time of these calls is 0.99 to
1.00. Updates of 64 and 100 bytes retire about 1% fewer in the first and second
programs and about 2% more in the third.

Small changes of a program move these counts. One more program, with the loop
of the first and another exported function around it, gave 0.998 for one call on
4 KiB and 1.015 for updates of 1 byte with inlining, where the first gives 1.020
and 0.894.

The remaining differences depend on the form of the calling program, and no
cause of them is proved. Against the module of PurRDF the move loses no speed
in these programs beyond the figures above that exceed 1.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory,
Linux 7.3 and rustc 1.103.0-nightly (47a8f579a). Other work loaded the machine
heavily, with a load average of 32 to 35, so the times are higher and more
scattered than on a quiet machine.

The benchmark of the crate times this crate alone.

```sh
make bench CRATE=thin-rust-md5
```

## Minimum memory

- `CurrentThreadWindow` measures zero allocations for `digest_parts` on
  4,096 bytes in pieces of up to 100 bytes and for reuse on the same input.
  The iterator itself is the caller's choice.
- A hasher holds its state of 16 bytes, one partial block and two counts.

## Trade-offs

- MD5 is broken for security. No speed makes it fit for data that someone else
  chooses.
- Dropping a hasher overwrites its message bytes, which costs a fill of the
  buffer.
- Each call of `update` has a fixed cost, so many short updates cost more than
  one long one.
