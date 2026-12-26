<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-multiset`

One change of a `Multiset256` is four additions of 64-bit words and one of the
count. An identity reads every member. See the [README](README.md) for the
items.

## Automatic

- The work of one change is the same for every value and for a set of any size.
- The accounting preimage hands over the count and the sum as one part, which
  costs a digest less than two short ones.
- The sink is a type parameter, so the compiler can put its code in place of
  the calls.

## Opt-in

- Keep one `Multiset256` for each worker or each part of a store, and join them
  with `combine`. No member is read twice.
- Compare the values themselves where both sides hold them. The digest of the
  accounting preimage is for a place that has room for 32 bytes alone.
- Keep the members sorted where identities are asked for often, so that
  `sorted_preimage_with` needs no sort before it.

## Maximum throughput

The code comes from the multiset module of PurRDF, and that module is the
measure. One program holds both and times them in 101 alternating pairs of
batches, with the same inputs. The workloads with BLAKE3 use the hasher
of PurRDF on both sides. The times are medians in nanoseconds for one
workload: "there" is the module of PurRDF and "here" this crate.

| Workload | `x86-64` there | `x86-64` here | `native` there | `native` here | WebAssembly there | WebAssembly here |
| --- | --- | --- | --- | --- | --- | --- |
| `insert`, 1,024 members | 712.6 | 711.7 | 435.5 | 423.6 | 5,072.1 | 5,309.0 |
| `remove`, 1,024 members | 1,167.8 | 1,168.8 | 1,624.9 | 1,514.5 | 4,788.2 | 4,820.6 |
| `combine`, 1,024 values | 1,092.5 | 1,087.1 | 500.8 | 529.1 | 4,570.4 | 4,537.7 |
| `subtract`, 1,024 values | 1,657.0 | 1,663.6 | 1,750.0 | 1,772.4 | 4,702.7 | 4,693.1 |
| Accounting preimage into BLAKE3 | 215.1 | 217.4 | 261.8 | 245.9 | 348.2 | 354.4 |
| Sorted preimage of 1,024 members into BLAKE3 | 11,926.0 | 11,944.3 | 12,085.3 | 12,437.0 | 68,030.8 | 70,154.5 |
| Sorted preimage of 16 members into BLAKE3 | 678.0 | 687.4 | 1,217.7 | 1,215.7 | 1,322.6 | 1,383.7 |

The next table gives the time and the retired instructions here divided by
those there, so a figure below 1 is less here. A time ratio is the median over
the pairs, and each of its cells has two runs.

| Workload | `x86-64` time | `native` time | WebAssembly time | `x86-64` instructions | `native` instructions | WebAssembly instructions |
| --- | --- | --- | --- | --- | --- | --- |
| `insert`, 1,024 members | 1.00, 1.00 | 1.00, 1.00 | 1.00, 1.00 | 1.000 | 1.000 | 1.000 |
| `remove`, 1,024 members | 1.00, 1.00 | 0.81, 0.93 | 0.99, 1.00 | 1.000 | 1.000 | 1.000 |
| `combine`, 1,024 values | 1.00, 1.00 | 1.00, 1.00 | 1.01, 1.00 | 1.000 | 1.000 | 1.002 |
| `subtract`, 1,024 values | 1.00, 1.00 | 1.01, 1.00 | 1.00, 1.00 | 1.000 | 1.000 | 0.999 |
| Accounting preimage into BLAKE3 | 0.98, 0.97 | 0.98, 0.97 | 0.99, 0.99 | 0.979 | 0.978 | 0.969 |
| Sorted preimage of 1,024 members into BLAKE3 | 1.00, 1.00 | 1.00, 1.00 | 1.01, 1.02 | 1.000 | 1.000 | 1.000 |
| Sorted preimage of 16 members into BLAKE3 | 1.01, 1.01 | 1.00, 1.00 | 1.03, 1.04 | 1.000 | 1.000 | 1.017 |

On the native builds no workload retires more instructions here than there, and
the accounting preimage takes 2% fewer. No time ratio is above 1.01. The
statements of the sum are unchanged, so a time ratio below 1 for `remove` is no
gain: two further builds with aligned functions and blocks gave 1.00 for it.

In WebAssembly the sorted preimage of 16 members took 1.7% more instructions
and 3 to 4% more time. The place where the hasher is compiled decides the
instructions, 260 for each call whatever the number of members. The statements
of PurRDF, moved from its crate into the calling program, took 15,356
instructions against 15,349 for this crate. The time of that form was not
measured. Every other WebAssembly count is at most 0.3% above the one there.
The cause of a difference that small was not looked for.

The instructions are those of `perf stat`, as the difference between a run and
a run with half as many calls. A WebAssembly count is that of Node.js with the
code compiled once by the optimizing compiler on one thread, and the median of
three counts.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory,
Linux 7.3, rustc 1.103.0-nightly (47a8f579a) and Node.js 27 for WebAssembly.
The times in the first table are those of the second run. Other work loaded the
machine, with a load average from 17 to 27, so the times are higher and more
scattered than on a quiet machine. The builds are release with thin link-time
optimization and one code generation unit. The native forms set
`-C target-cpu=x86-64` and `-C target-cpu=native`. The size of a program and the
time to compile it were not measured.

The benchmark of the crate times this crate alone.

```sh
make bench CRATE=thin-rust-multiset
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero.
- A `Multiset256` holds 48 bytes, whatever the number of members.
- `sorted_preimage_with` holds one member at a time. The sorted members are the
  caller's.

## Trade-offs

- The sum gives up the strength of an identity for its constant work. The
  documentation of the crate states what each value proves.
- The sum is stored as bytes, so each change reads and writes four words in the
  order of the encoding. A loop over many members keeps no other form between
  the changes.
- A build with debug assertions compares each member with the one before it. A
  build without them leaves the order to the caller.
