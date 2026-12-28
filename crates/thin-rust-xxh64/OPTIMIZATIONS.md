<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-xxh64`

The cost of a hash is one round for each stripe of 32 bytes, and a fixed end
that takes the last bytes and mixes the result. See the [README](README.md) for
the items.

## Resources

Keep a common prefix in an 80-byte state and hash independent suffixes with
`finish_with`. A whole slice needs no buffer.

## Automatic

- Whole stripes are read where they lie, at once and in a stream. `Xxh64`
  copies only the bytes that do not fill a stripe.
- The four accumulators of a round do not wait for each other, so the
  processor works on them side by side.
- An input shorter than one stripe goes straight to the end.

## Opt-in

Use `finish_with` for the last slice or when several suffixes share a
prefix. An aligned prefix needs no boundary copy. A partial stripe
uses at most 32 bytes of scratch. The rest of the suffix stays borrowed,
including its final tail. An ordinary stream still uses `update` and
`finish` for a prefix that must keep growing.

Use `hash_parts(seed, parts)` to consume borrowed fragments once. It takes
an iterator without collecting the parts. Zero or one fragment goes straight
to `hash`. With more fragments it borrows the last slice when the preceding
bytes end on a stripe boundary. Otherwise it uses the existing buffer
for the partial stripe.

In a caller with a 32-byte prefix and 47-byte suffix, cloning the state,
updating and finishing takes a median 24.8 ns (24.7–25.5), and
`finish_with` takes 13.5 ns (13.5–14.4). With a 33-byte prefix the
figures are 30.2 ns (30.1–31.7) and 28.8 ns (28.8–29.5).
These are seven batches of 5,000 calls after two warm-ups, one thread
on a Ryzen AI Max+ 395, x86-64 Linux, Rust `1.103.0-nightly`
(`47a8f579a`, optimization level 3). The seed is 5 and each byte is
seven times its index modulo 256. The caller checks against `hash`
outside timing. The host carries other work.

The next comparison uses the same machine, compiler, target, seed and
byte pattern. The input is a slice of borrowed parts. One caller uses
`update` for each part and calls `finish`. The other passes
`parts.iter().copied()` to `hash_parts`. Each row gives the median and
range in nanoseconds for one message over 21 batches after two warm-ups.
Each batch hashes 10,000 messages shorter than 100 bytes or 1,000 longer
messages. Both callers match `hash` and allocate nothing. A single part
and a prefix of 32 bytes favor the iterator here. For many small parts
the intervals overlap.

| Part lengths in bytes | Repeated updates | `hash_parts` |
| --- | --- | --- |
| 47 | 29.7 (25.7–32.4) | 19.9 (14.1–20.7) |
| 1 and 2 | 23.7 (13.8–25.1) | 24.1 (13.3–25.5) |
| 32 and 47 | 30.1 (29.1–38.5) | 23.0 (22.0–34.7) |
| 33 and 47 | 41.4 (32.4–44.7) | 40.2 (32.7–44.7) |
| 32 parts of 1 | 163.0 (107.9–216.5) | 174.4 (108.9–207.9) |
| 60 parts of 17 | 433.1 (397.2–612.3) | 409.6 (400.4–578.6) |
| 64, 1,024 and 2,048 | 198.9 (197.9–271.3) | 202.8 (198.7–255.0) |

- Hash bytes that you hold whole with one call of `hash`.
- Give a stream parts of a few hundred bytes or more. Parts shorter than a
  stripe are copied, and each call has a fixed cost.
- Clone an `Xxh64` that has absorbed a common prefix, in place of hashing the
  prefix again.

## Maximum throughput

These are medians in nanoseconds for one hash of the whole input, with the
least and the greatest of 25 batches in brackets. The build is release for the
default `x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Input | `hash` | `Xxh64`, parts of 17 bytes | `Xxh64`, parts of 4 KiB |
| --- | --- | --- | --- |
| 8 bytes | 3.8 (3.4 to 6.2) | — | — |
| 31 bytes | 12.6 (10.0 to 25.4) | 32.9 (31.6 to 60.6) | — |
| 32 bytes | 10.6 (9.9 to 13.8) | 31.4 (26.8 to 38.8) | — |
| 64 bytes | 13.1 (12.5 to 31.5) | 52.0 (42.9 to 63.5) | — |
| 256 bytes | 29.3 (21.6 to 53.0) | 303.0 (169.4 to 419.6) | — |
| 1 KiB | 129.6 (88.0 to 238.5) | 878.7 (615.5 to 1,463.0) | — |
| 8 KiB | 723.8 (576.8 to 3,372.5) | 4,979.9 (4,788.8 to 12,255.7) | 650.1 (594.8 to 946.1) |
| 1 MiB | 95,720.2 (76,610.9 to 160,992.9) | 697,671.4 (625,554.5 to 1,040,342.9) | 82,380.4 (77,433.0 to 174,822.2) |

The next table is the same for a build for the machine's own processor,
`target-cpu=native`.

| Input | `hash` | `Xxh64`, parts of 17 bytes | `Xxh64`, parts of 4 KiB |
| --- | --- | --- | --- |
| 8 bytes | 4.1 (4.0 to 4.2) | — | — |
| 31 bytes | 11.4 (8.8 to 15.4) | 30.7 (29.1 to 34.9) | — |
| 32 bytes | 11.7 (7.4 to 14.4) | 36.0 (33.2 to 42.3) | — |
| 64 bytes | 12.7 (10.5 to 13.3) | 50.3 (48.6 to 58.0) | — |
| 256 bytes | 20.2 (13.8 to 21.8) | 154.1 (147.3 to 177.4) | — |
| 1 KiB | 60.5 (47.6 to 75.3) | 565.0 (551.7 to 622.7) | — |
| 8 KiB | 611.3 (590.7 to 635.8) | 4,328.0 (4,125.5 to 4,584.3) | 639.4 (593.9 to 719.2) |
| 1 MiB | 79,867.5 (78,365.4 to 91,927.3) | 558,316.7 (538,105.4 to 636,484.2) | 79,687.2 (77,760.5 to 89,911.3) |

The next table is a WebAssembly build run by Node.js 27. A caller outside the
repository timed it from JavaScript over 25 batches, startup excluded.

| Input | `hash` | `Xxh64`, parts of 17 bytes |
| --- | --- | --- |
| 8 bytes | 5.8 (4.7 to 18.9) | 17.8 (9.2 to 19.3) |
| 64 bytes | 15.9 (10.7 to 24.7) | 63.8 (48.5 to 85.7) |
| 1 KiB | 112.0 (84.3 to 142.8) | 894.1 (565.6 to 2,472.8) |
| 1 MiB | 93,233.5 (67,988.9 to 118,487.4) | 830,211.8 (592,070.0 to 1,165,271.8) |

The specification makes each round of an accumulator wait for the one before,
and that chain of an addition, a rotation and a multiplication bounds the
speed of a long input. A wider vector holds no more accumulators, because there
are four. The crate therefore has one safe path and no kernel for a processor.

### Against the source of the move

The code comes from the `xxh64` module of PurRDF at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`. One program holds that file
without a change beside this crate, so one compiler with the same flags builds
both. Its lock file names no outside package. It timed both in 101 alternating
pairs of batches. This is the median over the pairs of the time here
divided by the time there, in two runs of the program for each build.

| Operation | Input | `x86-64` | `native` |
| --- | --- | --- | --- |
| `hash` | empty | 1.001 and 1.000 | 1.161 and 1.163 |
| `hash` | 8 bytes | 1.001 and 1.002 | 1.031 and 1.040 |
| `hash` | 16 bytes | 1.001 and 1.003 | 1.033 and 1.059 |
| `hash` | 31 bytes | 0.997 and 0.998 | 1.010 and 1.002 |
| `hash` | 64 bytes | 0.998 and 0.996 | 1.001 and 1.008 |
| `hash` | 1 KiB | 1.001 and 1.001 | 1.006 and 1.001 |
| `hash` | 1 MiB | 0.999 and 0.998 | 1.000 and 0.999 |
| `Xxh64`, parts of 17 bytes | 64 bytes | 0.791 and 0.775 | 0.953 and 0.939 |
| `Xxh64`, parts of 17 bytes | 1 KiB | 0.777 and 0.750 | 0.840 and 0.837 |
| `Xxh64`, parts of 17 bytes | 1 MiB | 0.744 and 0.540 | 0.832 and 0.804 |
| `Xxh64`, parts of 4 KiB | 1 MiB | 0.996 and 1.022 | 0.999 and 1.000 |

`hash` is as fast as its source in the `x86-64` build, and within about 1% of it
from 31 bytes on in the `native` build. Below that two programs disagree on
the sign of the difference in the `native` build: this one measures 1.16 for
the empty input, and a second one measures 0.75 to 0.77. The difference is at
most about 1.3 ns, and its cause was not established. A stream in short parts is
faster, because its buffer is not overwritten after each stripe.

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
make bench CRATE=thin-rust-xxh64
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero.
- An `Xxh64` is 80 bytes. `hash` needs no buffer.

## Trade-offs

- `XXH64` reads fast and is fixed by formats, but it is no protection against
  someone who chooses the bytes. `thin-rust-sha2` is, at a lower speed.
- For a text of a few bytes `thin-rust-fnv` costs about the same and also runs
  at compile time.
- The buffer of an `Xxh64` is not overwritten after a stripe is taken, nor when
  the value is dropped. Input bytes can stay in memory, so the type is not for
  secrets. The `Debug` form does not show them.
