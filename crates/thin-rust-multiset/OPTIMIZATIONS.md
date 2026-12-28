<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-multiset`

One change of a `Multiset256` is four additions of 64-bit words and one of the
count. An identity reads every member. See the [README](README.md) for the
items.

## Resources

Keep the sum and population in 48 bytes. Check the preimage length before
emitting it. A fallible sink can stop after any accepted prefix.

## Automatic

- The work of one change is the same for every value and for a set of any size.
- The accounting preimage hands over the count and the sum as one part, which
  costs a digest less than two short ones.
- The sink is a type parameter, so the compiler can put its code in place of
  the calls.

## Opt-in

- Give a whole slice to `insert_slice` or `remove_slice` for one
  population check. Keep the scalar operations when members arrive singly.
- Use `try_sorted_preimage_with` for a checked stream. Use
  `try_sorted_slice_with` to reject a descending pair before writing.
- Keep one `Multiset256` for each worker or each part of a store, and join them
  with `combine`. No member is read twice.
- Compare the values themselves where both sides hold them. The digest of the
  accounting preimage is for a place that has room for 32 bytes alone.
- Keep the members sorted where identities are asked for often, so that
  `sorted_preimage_with` needs no sort before it.

## Maximum throughput

The code comes from the multiset module of PurRDF, and that module is the
measure: "there" is that module and "here" this crate. The figures belong to the
one program below and carry over to no other program without a measurement.

The program holds both sides. The hashing crate of PurRDF is built from its
source as a crate of its own, and it and this crate are path dependencies of the
program. Each side has one function for each workload, with the same statements
but for the calls under test. It is never inlined into its caller. Inputs and
results go through `black_box`. The number of members is known at run time
alone. The text of the domain is a constant of the build.

The workloads with BLAKE3 use the hasher of PurRDF on both sides.

The builds are release with `opt-level = 3`, thin link-time optimization and one
code generation unit. The native forms set `-C target-cpu=x86-64` and
`-C target-cpu=native`. WebAssembly is `wasm32-unknown-unknown`, run by the
Node.js that reports `v27.0.0-alpha.0.5.0`.

### Time

These are medians in nanoseconds for one workload, from the second of two runs
of 101 alternating pairs of batches on the same inputs. WebAssembly ran with no
flag, after batches that warm the engine up.

| Workload | `x86-64` there | `x86-64` here | `native` there | `native` here | WebAssembly there | WebAssembly here |
| --- | --- | --- | --- | --- | --- | --- |
| `insert`, 1,024 members | 712.6 | 711.7 | 435.5 | 423.6 | 5,072.1 | 5,309.0 |
| `remove`, 1,024 members | 1,167.8 | 1,168.8 | 1,624.9 | 1,514.5 | 4,788.2 | 4,820.6 |
| `combine`, 1,024 values | 1,092.5 | 1,087.1 | 500.8 | 529.1 | 4,570.4 | 4,537.7 |
| `subtract`, 1,024 values | 1,657.0 | 1,663.6 | 1,750.0 | 1,772.4 | 4,702.7 | 4,693.1 |
| Accounting preimage into BLAKE3 | 215.1 | 217.4 | 261.8 | 245.9 | 348.2 | 354.4 |
| Sorted preimage of 1,024 members into BLAKE3 | 11,926.0 | 11,944.3 | 12,085.3 | 12,437.0 | 68,030.8 | 70,154.5 |
| Sorted preimage of 16 members into BLAKE3 | 678.0 | 687.4 | 1,217.7 | 1,215.7 | 1,322.6 | 1,383.7 |

The next table gives the time and the retired instructions here divided by those
there, so a figure below 1 is less here. A time ratio is the median over the
pairs, and each of its cells has two runs.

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
the accounting preimage takes 2% fewer. No time ratio there is above 1.01. The
ratio below 1 for `remove` on `native` is no gain to count on. The same source
was built once more for each native form with the flags
`-C llvm-args=-align-all-functions=6` and
`-C llvm-args=-align-all-nofallthru-blocks=5`, which move the code, and `remove`
then gave 1.00.

In WebAssembly the sorted preimage of 16 members took 1.7% more instructions
here, 260 for each call, and 3 to 4% more time. In a second form of the program
the function on the side of PurRDF holds the statements of its module instead of
a call into its crate. In one count that form retires 15,356 instructions there
and 15,349 here. So the crate in which these statements are compiled decides the
difference in instructions. The time of the second form was not measured, and no
cause of the difference in time is proved. Every other WebAssembly count is at
most 0.3% above the one there, and the cause of a difference that small was not
looked for.

The instructions are those of `perf stat -e instructions:u`, as the difference
between a run and a run with half as many calls. A native figure is one count. A
WebAssembly figure is the median of three, with the flags
`--no-liftoff --single-threaded`.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory,
Linux 7.3 and rustc 1.103.0-nightly (47a8f579a). Other work loaded the machine,
with a load average from 17 to 27, so the times are higher and more scattered
than on a quiet machine. The size of a program and the time to compile it were
not measured.

The benchmark of the crate times this crate alone.

```sh
make bench CRATE=thin-rust-multiset
```

### Whole-slice changes

A separate test compares building one value from an empty set by
repeated insertion and by one call to `insert_slice`. Each cell gives the
median nanoseconds per set and the least and greatest time.

| Members | Scalar 0.1.0 | Scalar 0.1.1 | Slice 0.1.1 |
| ---: | ---: | ---: | ---: |
| 1 | 17.51 (16.73 to 19.02) | 7.77 (7.14 to 9.46) | 7.98 (7.57 to 13.83) |
| 4 | 46.48 (44.16 to 51.46) | 9.33 (8.14 to 10.65) | 8.90 (7.84 to 9.58) |
| 64 | 624.05 (614.78 to 662.18) | 60.63 (45.17 to 84.28) | 51.07 (31.70 to 52.22) |
| 1,024 | 9,746.51 (9,102.62 to 10,255.32) | 840.21 (695.53 to 911.54) | 725.37 (596.86 to 805.05) |

The caller rotates the order of three operations. Two warm-ups precede
eleven batches of 262,144 members. Byte `j` of member `i` is
`(11 * i + 7 * j) mod 256`. The caller checks both sum and population,
then times separate functions with inputs and results passed through
`black_box`. One thread ran on a busy Ryzen AI Max+ 395 with 93 GiB,
x86-64 Linux, Rust `1.103.0-nightly` (`47a8f579a`), optimization level 3,
default target features and separate library builds without cross-crate
link-time optimization. Inlining scalar updates into the caller accounts
for much of the difference from 0.1.0 in this build. The earlier comparison
with link-time optimization has different call costs.

In the compiled slice loop, four words of the sum stay in registers.
Each member contributes four loads and a chain of four additions. The
general case checks the population before the loop and stores the sum
once on exit. When the initial set is known to be empty, as in this
caller, the compiler omits the population check.

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero.
- A `Multiset256` holds 48 bytes, whatever the number of members.
- `sorted_preimage_with` holds one member at a time. The sorted members are the
  caller's.

## Trade-offs

- The sum gives up the strength of an identity for its constant work. The
  documentation of the crate states what each value proves.
- A slice update reads the original sum as four little-endian words and
  writes it back as bytes once. The sum alone cannot prove membership.
- `sorted_preimage_with` checks order in debug builds. The checked
  functions compare adjacent members in every build. Prevalidating a
  slice reads it once more on success.
