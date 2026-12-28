<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-frame`

A frame costs eight bytes for each length and one copy of each field, which the
sink forms leave to the sink. See the [README](README.md) for the items.

## Resources

Check the length with `frame_le_len`. Write the prefix and field into caller
storage or pass them to a sink without joining them.

## Automatic

- The sink forms hand each field over from where it lies and copy nothing.
- `frame_le` and `frame_be_labelled` reserve the whole frame before they write,
  so a buffer grows at most once for each call.
- The sink is a type parameter, so the compiler can put its code in place of
  the calls.

## Opt-in

- Frame straight into the digest with `frame_le_with`. A buffer for the whole
  preimage costs its memory and one more copy.
- Reserve the buffer once for many fields: eight bytes and the length of each.
- Frame a number or another `Display` value whose length you know with
  `frame_le_display_with`, and leave out the string.
- When the length is unknown, format once with `frame_le_display_into`
  for a slice or `frame_le_display` for a vector. Both fill in the length
  after the final write.
- Submit all pieces in one call with `frame_le_parts` or
  `frame_be_labelled_parts`. Use `try_frame_be_labelled_with` if a sink
  can refuse an individual piece.
- Start from a digest that has taken the domain, and clone it for each record,
  where the digest function allows it.

## Maximum throughput

### Callback and copy counts

With a 4,096-byte field and a two-byte UTF-8 label, a caller of 0.1.1
observed the counts below. The callbacks of `frame_le_parts` and
`frame_be_labelled_parts` checked that the payload pointer and length
matched the input. Each slice writer copied the whole frame to its
destination.

| Format | Calls with `_with` | Calls with `_parts` | Field bytes copied by `_parts` | Bytes written by `_into` |
| --- | --- | --- | --- | --- |
| Little-endian | 2 | 1 | 0 | 4,104 |
| Labelled | 4 | 1 | 0 | 4,114 |

One thread on x86-64 Linux 7.3 used `CurrentThreadWindow` over the system
allocator on an AMD Ryzen AI Max+ 395 with 93 GiB, rustc 1.103.0-nightly
(`47a8f579a`, `-O`, default target features). Both forms, the slice writes
and rendering `1234` once each into a slice and a reserved vector together
requested zero heap bytes. These counts exclude work a host does to handle
short writes.

### Existing sink and vector operations

The code comes from the framing module of PurRDF, and that module is the
measure: "there" is that module and "here" this crate. The figures belong to the
one program below and carry over to no other program without a measurement.

The program holds both sides. The hashing crate of PurRDF is built from its
source as a crate of its own, and it and this crate are path dependencies of the
program. Each side has one function for each workload, with the same statements
but for the calls under test. It is never inlined into its caller. Inputs and
results go through `black_box`. The length of a field is known at run time
alone, except for the 32 bytes of the fields that go into BLAKE3 and the stated
length of the rendered text, which are constants of the build.

The two workloads with BLAKE3 use the hasher of PurRDF on both sides. The
manifest has the layout of PurRDF's manifest of Parquet files: 16 bytes, then
for each of five files a framed name, a length and a digest.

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
| `frame_le`, 64 empty fields | 78.5 | 91.3 | 77.1 | 88.9 | 201.9 | 206.1 |
| `frame_le`, 64 fields of 8 bytes | 179.8 | 176.5 | 184.3 | 189.1 | 449.6 | 380.4 |
| `frame_le`, 64 fields of 32 bytes | 185.6 | 196.4 | 189.1 | 187.9 | 498.7 | 414.6 |
| `frame_le`, 64 fields of 256 bytes | 315.5 | 308.5 | 289.4 | 282.5 | 724.1 | 690.2 |
| `frame_le`, 32 bytes into a new `Vec` | 12.9 | 13.0 | 12.7 | 12.6 | 33.0 | 34.7 |
| `frame_be_labelled`, 64 values of 32 bytes | 464.3 | 469.7 | 442.1 | 434.2 | 894.3 | 873.9 |
| `frame_be_labelled`, 32 bytes into a new `Vec` | 16.6 | 16.6 | 18.9 | 19.7 | 30.2 | 30.8 |
| A manifest of five files | 172.2 | 176.6 | 169.4 | 167.8 | 149.2 | 146.3 |
| `frame_le_with`, 8 fields of 32 bytes into BLAKE3 | 506.7 | 518.1 | 478.7 | 478.6 | 891.5 | 880.2 |
| `try_frame_le_with`, 64 fields of 32 bytes | 127.9 | 128.8 | 123.8 | 126.4 | 141.5 | 144.1 |
| `frame_le_display_with`, 7 digits into BLAKE3 | 126.0 | 125.5 | 123.0 | 125.9 | 242.5 | 237.7 |

The next table gives the time and the retired instructions here divided by those
there, so a figure below 1 is less here. A time ratio is the median over the
pairs, and each of its cells has two runs.

| Workload | `x86-64` time | `native` time | WebAssembly time | `x86-64` instructions | `native` instructions | WebAssembly instructions |
| --- | --- | --- | --- | --- | --- | --- |
| `frame_le`, 64 empty fields | 1.24, 1.22 | 1.03, 1.15 | 0.98, 0.94 | 0.929 | 0.929 | 0.916 |
| `frame_le`, 64 fields of 8 bytes | 1.01, 1.00 | 0.99, 0.99 | 0.98, 0.93 | 0.977 | 0.978 | 0.951 |
| `frame_le`, 64 fields of 32 bytes | 1.01, 1.02 | 0.99, 1.00 | 0.98, 0.94 | 0.976 | 0.976 | 0.942 |
| `frame_le`, 64 fields of 256 bytes | 1.02, 0.98 | 0.98, 0.98 | 1.01, 0.92 | 0.980 | 0.980 | 0.958 |
| `frame_le`, 32 bytes into a new `Vec` | 1.00, 1.01 | 1.00, 0.99 | 0.99, 1.01 | 1.000 | 1.000 | 0.972 |
| `frame_be_labelled`, 64 values of 32 bytes | 1.01, 1.01 | 0.98, 1.00 | 1.01, 0.99 | 0.984 | 0.984 | 0.989 |
| `frame_be_labelled`, 32 bytes into a new `Vec` | 0.99, 1.00 | 1.00, 1.01 | 1.02, 1.03 | 0.989 | 0.997 | 0.994 |
| A manifest of five files | 1.02, 1.02 | 0.96, 0.95 | 1.00, 1.00 | 0.997 | 0.996 | 0.995 |
| `frame_le_with`, 8 fields of 32 bytes into BLAKE3 | 1.02, 1.02 | 1.00, 1.00 | 1.00, 1.02 | 0.998 | 0.998 | 0.999 |
| `try_frame_le_with`, 64 fields of 32 bytes | 1.00, 1.00 | 1.00, 1.00 | 1.01, 1.00 | 1.000 | 0.999 | 1.010 |
| `frame_le_display_with`, 7 digits into BLAKE3 | 1.00, 1.00 | 1.02, 1.03 | 1.00, 0.99 | 1.001 | 1.002 | 1.000 |

On the native builds no workload retires more instructions here than there, but
for two of about 1,500 in the rendered text. In WebAssembly the framing with a
budget gave 0.2%, 1.0% and 1.9% more in three counts, and every other workload
at most 0.3% more in any of them. The cause of these small differences was not
looked for.

The time of 64 empty fields is above 1 on the native builds, about 13
nanoseconds for all 64, with 7% fewer instructions. The same source was built
once more for each native form with the flags
`-C llvm-args=-align-all-functions=6` and
`-C llvm-args=-align-all-nofallthru-blocks=5`, which move the code. The workload
then gave 0.94 twice for `x86-64`, and 0.92 and 0.96 for `native`, and every
other workload lies between 0.98 and 1.02. So the alignment of the code moves
this ratio across 1, and an application can meet either case.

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
make bench CRATE=thin-rust-frame
```

## Minimum memory

- The sink forms, `prefix`, `frame_be_labelled_len` and every method of `Domain`
  allocate nothing.
- `frame_le` and `frame_be_labelled` allocate at most once for each call, and
  not where the buffer has room. For an empty `Vec` the request is the length of
  the frame. `tests/allocations.rs` holds these counts.
- A `Domain` is a reference to a constant text.

## Trade-offs

- A length has eight bytes also for a short field. A shorter form would need
  more than one layout or a limit, and stored identities fix this one.
- A forward-only sink needs the length before it accepts the field. Mutable
  storage lets the formatter write the length last. A formatting failure
  leaves the slice prefix untouched but can change bytes behind it. A vector
  returns to its original contents and length and may retain extra capacity.
- `frame_le_display_with` renders through the formatter of the standard
  library. For text that you already hold, `frame_le_with` is the cheaper form.
