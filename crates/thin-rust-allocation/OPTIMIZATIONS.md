<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-allocation`

The charge itself is an addition, a comparison and one call of the account for each
growth. The cost of an operation is that of its allocations and copies. See the
[README](README.md) for the items.

## Automatic

- A push without growth touches no account.
- A vector grows in place where the allocator can extend it. The account still covers the
  old and the new layout until the growth is complete.
- A boxed slice of exact capacity is converted without an allocation.
- `Memory::collect` and `Memory::try_map` reserve what the iterator promises.
- A clone of a shared value or a shared buffer is one atomic update and allocates nothing.
- `OrderedTable` stores its nodes in one array and reuses the slots of removed entries.
- On every target but WebAssembly the kernel makes a box and a shared owner in one
  allocation, keeps the address of a view, and shrinks a slice from 1,024 bytes in place.

## Opt-in

- Reserve a known size once with `Memory::reserve`. A growth can copy the vector, and
  the account carries both layouts until it is complete.
- Give `Memory::boxed_slice` a vector of exact capacity. A vector with spare capacity is
  copied or resized.
- Take `try_boxed_one` in place of `try_boxed` where a `Box<[T; 1]>` serves and the code
  runs in WebAssembly. It makes one allocation there and never stops the process.
- Keep the closure of a view constant-time. The base path calls it for each borrow, and a
  nested view calls one for each level.
- Keep the reference that a `Deref` gives for the length of a loop, so that the owner is
  followed once.
- Leave `Admission::progress_enabled` false where nothing can cancel the work. A growth
  with progress always takes a second buffer.
- Take `bounded_growth_capacity` for a vector as large as a whole data set. It copies more
  often and holds less.

## Maximum throughput

Every table gives the time of one operation as a median with the 95 percent interval in
brackets. A freeze is `Memory::boxed_slice` of a vector that holds a quarter more than it
uses, and a word has 8 bytes.

### The kernel against the base path

One program linked both builds of the crate. It timed 61 pairs of batches of each row and
changed the order of the two in every pair, so that both saw the same load. The
instructions are those of the processor in user mode, as the difference of two run
lengths divided by the operations. Rows that make a value include its release.

| Work | Kernel, ns | Base, ns | Kernel, instructions | Base, instructions |
| --- | ---: | ---: | ---: | ---: |
| Box 64 bytes | 6.58 (5.30 to 6.91) | 15.3 (12.6 to 16.4) | 78 | 185 |
| Box 4,096 bytes | 69.6 (65.5 to 77.1) | 84.7 (81.4 to 91.1) | 544 | 833 |
| Freeze 16 words | 18.1 (16.5 to 21.0) | 17.5 (16.5 to 19.7) | 276 | 271 |
| Freeze 128 words | 23.9 (23.6 to 24.7) | 31.2 (30.8 to 32.3) | 530 | 540 |
| Freeze 256 words | 28.0 (26.5 to 31.8) | 51.2 (47.6 to 60.5) | 579 | 829 |
| Freeze 1,024 words | 72.1 (70.5 to 79.9) | 140 (136 to 146) | 841 | 1,377 |
| Freeze 65,536 words | 3,838 (3,783 to 3,912) | 14,474 (14,184 to 14,898) | 23,182 | 47,766 |
| `Shared::try_new`, 64 bytes | 10.5 (10.3 to 10.7) | 21.5 (21.0 to 22.1) | 82 | 182 |
| Clone and drop a `Shared` | 13.9 (13.8 to 14.6) | 14.0 (13.8 to 14.4) | 17 | 14 |
| Read a word of a `Shared` | 0.53 (0.41 to 0.67) | 0.74 (0.61 to 1.14) | 6 | 9 |
| `Shared::get_mut` | 0.99 (0.96 to 1.00) | 8.67 (8.63 to 8.70) | 11 | 18 |
| Clone an owner into a view | 14.9 (14.1 to 15.2) | 33.2 (32.3 to 34.3) | 16 | 119 |
| Project a view | 13.9 (13.7 to 14.1) | 46.0 (45.7 to 47.0) | 18 | 134 |
| Clone and drop a view | 14.2 (13.8 to 14.9) | 28.0 (27.6 to 28.8) | 19 | 23 |
| Read a view | 0.38 (0.38 to 0.39) | 1.75 (1.72 to 1.79) | 6 | 19 |
| Read a view of a view | 0.44 (0.39 to 0.49) | 3.61 (3.40 to 3.84) | 6 | 31 |
| `SharedOwned`, 64 bytes | 10.7 (10.5 to 11.2) | 23.7 (23.2 to 24.5) | 85 | 191 |
| Clone and drop a `SharedOwned` | 15.1 (15.0 to 15.5) | 14.0 (13.8 to 14.2) | 34 | 15 |
| Read a word of a `SharedOwned` | 2.16 (2.08 to 2.22) | 2.16 (2.08 to 2.21) | 12 | 14 |
| Make 8 shared buffers of 17 words | 215 (205 to 222) | 261 (250 to 272) | 2,185 | 2,265 |
| Clone and drop a shared buffer | 14.5 (14.2 to 14.9) | 14.3 (14.0 to 14.5) | 20 | 16 |
| Read a word of a shared buffer | 0.84 (0.77 to 0.92) | 0.75 (0.74 to 0.79) | 13 | 13 |

A box and a shared owner cost one allocation in place of two. A read of a `Shared` or of
its view follows one pointer less. `SharedOwned` keeps its form for the cost of making
one, and its clone takes about a nanosecond longer than on the base path. A freeze below
1,024 bytes has one form.

### Forms without a gain

The crate leaves these unsafe forms out, because none of them has a clear gain over its
base form. The method is the same, and the base forms are in use on every path.

| Work | Kernel, ns | Base, ns | Kernel, instructions | Base, instructions |
| --- | ---: | ---: | ---: | ---: |
| Freeze 16 words, resized in place | 51.5 (50.7 to 67.3) | 25.1 (25.0 to 25.1) | 530 | 271 |
| Freeze 64 words, resized in place | 49.1 (48.9 to 49.2) | 27.8 (27.4 to 31.5) | 523 | 288 |
| Move 16 words, a step before each piece | 27.4 (26.9 to 27.9) | 26.2 (25.7 to 26.6) | 311 | 300 |
| Move 1,024 words, the same | 274 (264 to 281) | 225 (217 to 229) | 2,271 | 1,687 |
| Move 65,536 words, the same | 17,759 (17,322 to 17,982) | 18,807 (18,539 to 19,110) | 105,106 | 66,218 |
| Make 8 packed buffers of 17 words | 336 (331 to 354) | 271 (269 to 282) | 2,022 | 2,235 |
| Make 64 packed buffers of 1,024 words | 38,718 (37,568 to 39,407) | 9,232 (9,024 to 9,364) | 462,435 | 53,874 |
| Fill a packed buffer of 17 words | 14.3 (11.7 to 15.3) | 16.6 (15.7 to 16.9) | 186 | 168 |
| Clone and drop a packed buffer | 27.8 (27.6 to 28.1) | 14.1 (14.0 to 14.3) | 42 | 16 |
| Read a word of a packed buffer | 1.43 (1.41 to 1.45) | 1.02 (1.00 to 1.03) | 18 | 13 |

Resizing in place starts to gain at 128 words. A copy with a step before each piece of 256
bytes takes 22 percent longer than one copy after all steps at 1,024 words and 6 percent
less at 65,536, for 35 and 59 percent more instructions. Packing all destinations of an
array into one block of elements takes four allocations whatever their number. It counts
twice for each clone and writes its elements one by one.

### This crate against the standard library

"Standard" is the form of the standard library for the same work, which charges no account
and has no typed refusal: `Box::new`, `Arc`, `Vec::into_boxed_slice`, `Vec::push` and
`BTreeMap`. The crate holds its kernel.

| Work | This crate, ns | Standard, ns |
| --- | ---: | ---: |
| Box 64 bytes, `try_boxed` | 7.02 (6.34 to 7.09) | 6.56 (5.73 to 6.62) |
| Box 64 bytes, `try_boxed_one` | 5.87 (5.43 to 6.35) | 6.56 (5.73 to 6.62) |
| Share 64 bytes, `Shared` | 12.0 (11.6 to 12.2) | 17.8 (17.6 to 18.5) |
| Share 64 bytes, `SharedOwned` | 11.2 (10.6 to 11.8) | 17.8 (17.6 to 18.5) |
| Clone and drop a `Shared` | 14.2 (14.0 to 14.5) | 14.8 (14.0 to 14.9) |
| Read a word of a `Shared` | 0.59 (0.59 to 0.64) | 0.48 (0.45 to 0.53) |
| Freeze 16 words | 39.3 (34.7 to 42.1) | 25.7 (23.9 to 30.0) |
| Freeze 1,024 words | 44.8 (39.1 to 56.8) | 51.8 (43.3 to 64.5) |
| Freeze 65,536 words | 128 (121 to 137) | 131 (115 to 147) |
| Push 1,024 words | 743 (708 to 874) | 770 (733 to 822) |
| Fill a table with 1,024 keys | 48,800 (46,360 to 50,170) | 12,910 (12,530 to 14,270) |
| Find 1,024 keys | 11,560 (11,440 to 11,770) | 10,020 (9,691 to 10,610) |
| Walk 1,024 keys in order | 6,199 (6,023 to 6,542) | 702 (624 to 790) |

A growth of 1,024 words to twice the capacity takes 1,637 (1,576 to 2,462) ns with
progress and 1,604 (1,510 to 1,689) ns without it.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), release profile, default target features, one
thread and the allocator of the GNU C library. Other work loaded it heavily, with a load
average of 35 to 56. The times are therefore higher and more scattered than on a quiet
machine, and the order of two rows whose intervals meet is not established. The
instruction counts do not depend on the load. WebAssembly was not measured.

The first command gives the last table. The second gives the same rows for the base path.

```sh
make bench CRATE=thin-rust-allocation
RUSTFLAGS='--cfg thin_rust_allocation_base' make bench CRATE=thin-rust-allocation
```

## Minimum memory

`tests/allocations.rs` holds the number of allocations of every operation on both paths.

| Operation | Kernel | Base path |
| --- | --- | --- |
| A charged buffer, `try_boxed_one` | 1 | 1 |
| `try_boxed`, `Memory::boxed` | 1 | 2, one after the other |
| `Memory::boxed_slice` with spare capacity, below 1,024 bytes | 1 | 1 |
| `Memory::boxed_slice` with spare capacity, from 1,024 bytes | 0, and 1 resize | 1 |
| `Shared`, `SharedOwned`, `SharedText` | 1 | 2 |
| `retain_native_cause` | 2 | 4 |
| `Shared::into_view`, `SharedView::try_project` | 0 | 1 |
| `n` shared buffers | `1 + 2n` | `1 + 2n` |
| A clone, a read, a missed projection | 0 | 0 |

- The account sees the requested layouts alone. The README lists the words beyond them for
  each shared owner. Set a limit with room for them where many small values are shared.
- Release a buffer through its account as soon as it is done, with `release_vec`,
  `release_string` or `OrderedTable::release`. `OrderedTable::clear` keeps the array.
- A `SharedView` keeps the whole value alive, however small its part is.

## Trade-offs

- The base path keeps the value of a shared owner in storage of its own, so its refusal is
  typed in safe code. That takes a second allocation and one more pointer for each read.
- A handle has the same size on both paths, so that a limit on an array of handles refuses
  the same input. A `SharedOwned` on the base path and a `SharedView` on the kernel each
  carry one unused word for it.
- Freezing a vector with spare capacity charges both layouts, so that a refusal keeps the
  original.
- A moved vector asks for all of its progress steps before it copies. A refused step
  leaves the original complete, and the copy after the last step is not interrupted.
- `OrderedTable` is slower than `BTreeMap` in every row above. It is for a table whose
  storage must be charged and refused.
