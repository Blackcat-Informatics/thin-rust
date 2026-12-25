<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-xxh64`

The cost of a hash is one round for each stripe of 32 bytes, and a fixed end
that takes the last bytes and mixes the result. See the [README](README.md) for
the items.

## Automatic

- Whole stripes are read where they lie, at once and in a stream. `Xxh64`
  copies only the bytes that do not fill a stripe.
- The four accumulators of a round do not wait for each other, so the
  processor works on them side by side.
- An input shorter than one stripe goes straight to the end.

## Opt-in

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

A WebAssembly build run by Node.js 27 takes 5.8 ns for 8 bytes, 15.9 ns for
64 bytes, 112 ns for 1 KiB and 93 µs for 1 MiB with `hash`. In parts of 17
bytes it takes 17.8 ns, 63.8 ns, 894 ns and 830 µs. A caller outside the
repository timed it from JavaScript over 25 batches, startup excluded.

The specification makes each round of an accumulator wait for the one before,
and that chain of an addition, a rotation and a multiplication bounds the
speed of a long input. A wider vector holds no more accumulators, because there
are four. The crate therefore has one safe path and no kernel for a processor.

### Against the source of the move

The code comes from the `xxh64` module of PurRDF. One program timed both in 101
alternating pairs of batches. This is the median over the pairs of the time here
divided by the time there, in two runs of the program for each build.

| Operation | Input | `x86-64` | `native` |
| --- | --- | --- | --- |
| `hash` | 8 bytes | 1.001 and 1.002 | 1.031 and 1.040 |
| `hash` | 31 bytes | 0.997 and 0.998 | 1.010 and 1.002 |
| `hash` | 64 bytes | 0.998 and 0.996 | 1.001 and 1.008 |
| `hash` | 1 KiB | 1.001 and 1.001 | 1.006 and 1.001 |
| `hash` | 1 MiB | 0.999 and 0.998 | 1.000 and 0.999 |
| `Xxh64`, parts of 17 bytes | 64 bytes | 0.791 and 0.775 | 0.953 and 0.939 |
| `Xxh64`, parts of 17 bytes | 1 KiB | 0.777 and 0.750 | 0.840 and 0.837 |
| `Xxh64`, parts of 17 bytes | 1 MiB | 0.744 and 0.540 | 0.832 and 0.804 |
| `Xxh64`, parts of 4 KiB | 1 MiB | 0.996 and 1.022 | 0.999 and 1.000 |

`hash` is as fast as its source. In the `native` build the compiler makes the
same instructions for both, so what is left there at 8 bytes comes from
where the two copies lie in the program. A stream in short parts is faster,
because its buffer is not overwritten after each stripe.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3 and
rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the machine busy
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
- The buffer of an `Xxh64` keeps its last bytes until they are replaced. The
  `Debug` form does not show them.
