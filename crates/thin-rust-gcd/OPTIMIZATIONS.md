<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-gcd`

One function, Euclid's algorithm. See the [README](README.md).

## Resources

No allocation, no state and no table.

## Automatic

- Once both values fit in 64 bits, each remainder is a 64-bit one.

## Opt-in

- Call `gcd` in a `const` item for a divisor that is known when you compile.

## Maximum throughput

Run `make bench CRATE=thin-rust-gcd` to repeat the measurements. Each figure is
the median of 11 batches of 81,920 calls after one batch to warm up. The sets
are pairs of byte strides up to 4,096 bits, pairs of random 64-bit values and
pairs of random 128-bit values. Rust 1.103.0 nightly `47a8f579a`, x86-64 Linux,
Ryzen AI Max+ 395, load average near 32 during the run.

| Set | Median ns | Min to max ns |
| --- | ---: | ---: |
| Byte strides | 13.9 | 12.3 to 15.6 |
| 64-bit | 150.2 | 139.8 to 177.1 |
| 128-bit | 630.0 | 614.8 to 651.4 |

A comparison on the same machine, in one program outside the workspace, ran
this algorithm beside `wide::gcd` of `purrdf-xsd` 5.1.3 and beside a binary
algorithm on 4,096 pairs of each set, with a load average near 41. The three
gave the same answers. Median ns for each call:

| Set | `purrdf-xsd` | Euclid with 64-bit remainders | Binary |
| --- | ---: | ---: | ---: |
| Byte strides | 35.5 (33.6 to 52.5) | 13.7 (13.1 to 16.1) | 31.4 (23.1 to 36.8) |
| 64-bit | 172.3 (166.4 to 189.6) | 169.3 (154.8 to 192.5) | 242.7 (234.8 to 282.2) |
| 128-bit | 665.1 (635.7 to 703.7) | 706.1 (646.5 to 827.2) | 455.5 (443.6 to 490.6) |

The comparison harness had no warm-up batch. On the 128-bit pairs, `purrdf-xsd`
and Euclid changed order between repeated runs, so their difference is within
the spread. Euclid is faster on byte strides in every run.

The crate takes Euclid's algorithm for the strides of record layouts. A caller
whose values all exceed 64 bits gains nothing over `purrdf-xsd`.

### Caller comparison

The caller is `isotrip-value`, whose layout compiler checks that two arrays of
a layout do not share a bit (`progressions_share`, which calls `gcd` on the two
strides). One scratch copy of that crate used its own `gcd`, and a second
copy used `thin_rust_gcd::gcd`. Nothing else changed. The same harness, outside
the workspace, compiled 3,000 random layouts of two unsigned arrays each, with
element widths of 1 to 64 bits, counts of 2 to 512 and strides that are whole
multiples of the width, in a 64 KiB image. Each pass compiled every layout
once. Median of 11 batches after one warm-up batch, Rust 1.103.0 nightly
`47a8f579a`, release profile, x86-64 Linux, load average near 30:

| Version of `gcd` in the caller | Median µs per layout | Min to max µs |
| --- | ---: | ---: |
| `purrdf-xsd` 5.1.3 | 1.66 | 1.54 to 2.33 |
| `thin-rust-gcd` | 1.08 | 1.06 to 1.18 |

Both versions gave the same result for all 3,000 layouts, accepted or refused
with the same error. The whole compile is timed, so the figure includes the
other work of compiling a layout, and the difference is the effect on the
caller and not on `gcd` alone.

## Minimum memory

No memory beyond the two arguments.

## Trade-offs

- A binary algorithm would be faster on two full 128-bit values and slower on
  strides.
- The crate has no unsafe code.
