<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-allocation`

The charge itself is an addition, a comparison and one call of the account for each
growth. The cost of an operation is that of its allocations and copies. See the
[README](README.md) for the items.

## Resources

Charge each buffer to a memory account before allocation. Reserve table
capacity for a batch or build from sorted unique keys. A limit refusal leaves
the account usable.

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

- For strictly increasing keys, use `OrderedTable::from_sorted`. With an exact
  size hint, one allocation holds every slot of a nonempty table. For arbitrary
  keys, reserve additional entries with `OrderedTable::reserve`.
- Reserve a known size once with `Memory::reserve`. A growth can copy the vector, and
  the account carries both layouts until it is complete.
- Give `Memory::boxed_slice` a vector of exact capacity. A vector with spare capacity is
  copied or resized.
- Take `try_boxed_one` in place of `try_boxed` where a `Box<[T; 1]>` serves and the code
  runs in WebAssembly. It makes one allocation there and never stops the process.
- Keep the closure of a view constant-time. The base path calls it for each borrow, and a
  nested view calls one for each level.
- Keep a view in place of making or projecting one for each read, and hold the reference
  that it gives while reading many times. This matters most in
  [WebAssembly](#webassembly).
- Keep the reference that a `Deref` gives for the length of a loop, so that the owner is
  followed once.
- Leave `Admission::progress_enabled` false where nothing can cancel the work. A string
  that grows with progress always takes a second buffer, and so does a vector of less than
  1,024 bytes.
- Take `bounded_growth_capacity` for a vector as large as a whole data set. It copies more
  often and holds less.

## Maximum throughput

Unless a table says otherwise, it gives the time of one operation as a median with the 95
percent interval in brackets. A freeze is `Memory::boxed_slice` of a vector that holds a
quarter more than it uses, a growth is `Memory::reserve` of twice the capacity of a full
vector, and a word has 8 bytes. Every row that makes a value includes its release, and a
freeze or a growth includes making the vector that it starts with.

### The kernel against the base path

One program linked both builds of the crate and the [donor](#comparison-with-the-donor).
It timed 61 rounds of batches of each row and changed the order of the three in every
round, so that all saw the same load. The instructions are those of the processor in user
mode, as the difference of two run lengths divided by the operations. The program is not
part of the repository.

| Work | Kernel, ns | Base, ns | Kernel, instructions | Base, instructions |
| --- | ---: | ---: | ---: | ---: |
| Box 64 bytes | 4.07 (3.88 to 4.83) | 10.7 (9.77 to 12.5) | 78 | 185 |
| Box 4,096 bytes | 92.4 (77.7 to 93.3) | 119 (103 to 120) | 544 | 833 |
| Freeze 16 words | 25.0 (24.8 to 26.2) | 24.9 (24.8 to 25.6) | 307 | 302 |
| Freeze 128 words | 39.8 (36.5 to 47.7) | 44.6 (42.4 to 47.0) | 567 | 585 |
| Freeze 256 words | 47.1 (40.2 to 53.6) | 72.6 (63.0 to 83.2) | 616 | 874 |
| Freeze 1,024 words | 80.6 (77.2 to 83.9) | 142 (140 to 150) | 878 | 1,423 |
| Freeze 65,536 words | 3,869 (3,805 to 3,943) | 13,214 (12,855 to 13,444) | 23,219 | 47,810 |
| `Shared::try_new`, 64 bytes | 10.1 (10.1 to 10.3) | 20.8 (20.6 to 20.9) | 82 | 182 |
| Clone and drop a `Shared` | 13.8 (13.6 to 13.9) | 13.7 (13.6 to 13.8) | 17 | 14 |
| Read a word of a `Shared` | 0.42 (0.40 to 0.44) | 0.62 (0.60 to 0.64) | 6 | 9 |
| `Shared::get_mut` | 0.85 (0.77 to 0.93) | 8.53 (8.45 to 8.64) | 12 | 18 |
| Clone an owner into a view | 14.8 (14.7 to 15.2) | 33.9 (33.4 to 34.3) | 16 | 120 |
| Project a view | 14.3 (14.2 to 14.7) | 53.3 (53.1 to 53.9) | 18 | 152 |
| Clone and drop a view | 14.4 (14.2 to 14.6) | 28.0 (27.8 to 28.5) | 19 | 23 |
| Read a view | 0.42 (0.41 to 0.44) | 2.09 (2.03 to 2.13) | 6 | 19 |
| Read a view of a view | 0.45 (0.44 to 0.47) | 4.02 (3.95 to 4.32) | 6 | 32 |
| `SharedOwned`, 64 bytes | 11.2 (11.1 to 11.6) | 22.9 (22.1 to 23.6) | 86 | 191 |
| Clone and drop a `SharedOwned` | 13.7 (13.5 to 13.8) | 14.0 (13.9 to 14.1) | 19 | 15 |
| Read a word of a `SharedOwned` | 0.68 (0.63 to 0.77) | 2.08 (2.04 to 2.16) | 8 | 14 |
| Make 1 shared buffer of 4 words | 43.9 (42.5 to 45.5) | 55.8 (55.4 to 56.9) | 386 | 490 |
| Make 4 shared buffers of 4 words | 92.6 (91.5 to 93.2) | 153 (152 to 155) | 530 | 1,240 |
| Make 64 shared buffers of 4 words | 1,142 (1,114 to 1,156) | 4,176 (4,094 to 4,254) | 3,136 | 43,388 |
| Make 1,024 shared buffers of 4 words | 17,624 (17,555 to 17,753) | 70,852 (70,207 to 71,308) | 42,205 | 747,824 |
| Make 8 shared buffers of 17 words | 162 (147 to 177) | 273 (239 to 283) | 961 | 2,374 |
| Make 64 shared buffers of 32 words | 1,107 (1,094 to 1,150) | 3,289 (3,023 to 3,433) | 3,274 | 39,486 |
| Make 64 shared buffers of 1,024 words | 5,886 (5,580 to 6,195) | 8,848 (7,165 to 9,414) | 17,023 | 55,023 |
| Fill a shared buffer of 17 words | 19.9 (18.4 to 20.9) | 17.7 (17.1 to 18.5) | 162 | 168 |
| Clone and drop a shared buffer | 14.9 (14.7 to 15.1) | 14.8 (14.6 to 15.0) | 18 | 16 |
| Read a word of a shared buffer | 0.68 (0.67 to 0.68) | 1.01 (1.01 to 1.03) | 9 | 13 |

A box and a shared owner cost one allocation in place of two. A read of a `Shared` or of
its view follows one pointer less, and a `SharedOwned` finds its value by an offset. An
array of shared buffers costs two allocations whatever its number of buffers, where the
base path makes two for each buffer. A freeze below 1,024 bytes has one form.

Two unsafe forms are left out, because they have no clear gain over their base form.
Resizing a buffer below 1,024 bytes in place takes longer than the copy. A vector that
grows with progress asks for all of its steps first and is then resized by the allocator.
A copy that asks before each piece of 256 bytes is slower, as the growths from 1,024 words
in the next table show.

### Comparison with the donor

The donor is the allocation module of PurRDF's `purrdf-lex` at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`, which has unsafe forms on every target. "This
crate" is the kernel. The ratio is that of the medians, and a value below 1 means that
this crate takes less time.

| Work | This crate, ns | Donor, ns | Ratio | This crate, instructions | Donor, instructions |
| --- | ---: | ---: | ---: | ---: | ---: |
| Box 64 bytes | 4.07 (3.88 to 4.83) | 4.00 (3.87 to 4.31) | 1.02 | 78 | 78 |
| Box 4,096 bytes | 92.4 (77.7 to 93.3) | 92.1 (89.2 to 92.9) | 1.00 | 544 | 544 |
| Freeze 16 words | 25.0 (24.8 to 26.2) | 42.0 (40.7 to 44.2) | 0.60 | 307 | 553 |
| Freeze 128 words | 39.8 (36.5 to 47.7) | 43.9 (38.9 to 48.8) | 0.91 | 567 | 563 |
| Freeze 256 words | 47.1 (40.2 to 53.6) | 57.5 (52.8 to 59.4) | 0.82 | 616 | 612 |
| Freeze 1,024 words | 80.6 (77.2 to 83.9) | 78.2 (76.6 to 83.3) | 1.03 | 878 | 875 |
| Freeze 65,536 words | 3,869 (3,805 to 3,943) | 3,803 (3,768 to 3,895) | 1.02 | 23,219 | 23,216 |
| Grow 16 words with progress | 36.7 (36.7 to 36.8) | 34.9 (34.6 to 35.1) | 1.05 | 342 | 344 |
| Grow 1,024 words with progress | 122 (116 to 124) | 241 (239 to 245) | 0.50 | 1,166 | 2,288 |
| Grow 65,536 words with progress | 6,581 (6,529 to 6,666) | 14,297 (14,182 to 14,718) | 0.46 | 41,484 | 103,105 |
| `Shared::try_new`, 64 bytes | 10.1 (10.1 to 10.3) | 10.1 (10.0 to 10.2) | 1.01 | 82 | 82 |
| Clone and drop a `Shared` | 13.8 (13.6 to 13.9) | 13.8 (13.6 to 14.1) | 1.00 | 17 | 17 |
| Read a word of a `Shared` | 0.42 (0.40 to 0.44) | 0.43 (0.41 to 0.44) | 0.98 | 6 | 6 |
| `Shared::get_mut` | 0.85 (0.77 to 0.93) | 0.96 (0.88 to 1.02) | 0.89 | 12 | 11 |
| Clone an owner into a view | 14.8 (14.7 to 15.2) | 14.9 (14.6 to 15.3) | 0.99 | 16 | 15 |
| Project a view | 14.3 (14.2 to 14.7) | 14.4 (14.2 to 15.0) | 1.00 | 18 | 17 |
| Clone and drop a view | 14.4 (14.2 to 14.6) | 14.4 (14.3 to 14.5) | 1.00 | 19 | 19 |
| Read a view | 0.42 (0.41 to 0.44) | 0.40 (0.38 to 0.43) | 1.05 | 6 | 6 |
| Read a view of a view | 0.45 (0.44 to 0.47) | 0.76 (0.67 to 0.77) | 0.60 | 6 | 6 |
| `SharedOwned`, 64 bytes | 11.2 (11.1 to 11.6) | 11.5 (11.3 to 12.1) | 0.97 | 86 | 86 |
| Clone and drop a `SharedOwned` | 13.7 (13.5 to 13.8) | 15.6 (15.5 to 15.9) | 0.88 | 19 | 37 |
| Read a word of a `SharedOwned` | 0.68 (0.63 to 0.77) | 2.11 (2.07 to 2.19) | 0.32 | 8 | 11 |
| Make 1 shared buffer of 4 words | 43.9 (42.5 to 45.5) | 83.8 (82.8 to 87.0) | 0.52 | 386 | 703 |
| Make 4 shared buffers of 4 words | 92.6 (91.5 to 93.2) | 164 (163 to 166) | 0.56 | 530 | 931 |
| Make 64 shared buffers of 4 words | 1,142 (1,114 to 1,156) | 1,769 (1,732 to 1,796) | 0.65 | 3,136 | 5,632 |
| Make 1,024 shared buffers of 4 words | 17,624 (17,555 to 17,753) | 27,437 (27,125 to 27,531) | 0.64 | 42,205 | 79,326 |
| Make 8 shared buffers of 17 words | 162 (147 to 177) | 360 (296 to 372) | 0.45 | 961 | 2,191 |
| Make 64 shared buffers of 32 words | 1,107 (1,094 to 1,150) | 2,844 (2,496 to 3,022) | 0.39 | 3,274 | 19,977 |
| Make 64 shared buffers of 1,024 words | 5,886 (5,580 to 6,195) | 46,656 (40,031 to 49,347) | 0.13 | 17,023 | 528,005 |
| Fill a shared buffer of 17 words | 19.9 (18.4 to 20.9) | 42.4 (40.5 to 44.8) | 0.47 | 162 | 524 |
| Clone and drop a shared buffer | 14.9 (14.7 to 15.1) | 29.4 (29.0 to 29.8) | 0.51 | 18 | 42 |
| Read a word of a shared buffer | 0.68 (0.67 to 0.68) | 1.57 (1.54 to 1.59) | 0.43 | 9 | 18 |
| Push 1,024 words | 1,843 (1,805 to 1,877) | 1,832 (1,790 to 1,880) | 1.01 | 20,674 | 20,675 |
| Push 200 texts of 9 bytes | 1,304 (1,276 to 1,325) | 1,201 (1,167 to 1,250) | 1.09 | 10,403 | 10,250 |
| Push 256 words on a heap | 1,944 (1,910 to 1,992) | 3,384 (3,253 to 3,463) | 0.57 | 23,821 | 23,316 |
| Sort 256 words | 4,674 (4,580 to 4,725) | 4,780 (4,680 to 4,818) | 0.98 | 50,500 | 50,499 |
| Format a number | 50.9 (49.6 to 51.7) | 48.9 (48.2 to 49.8) | 1.04 | 420 | 400 |
| Fill a table with 1,024 keys | 81,163 (76,155 to 90,121) | 83,047 (71,788 to 96,692) | 0.98 | 981,483 | 978,400 |
| Find 1,024 keys | 20,019 (19,270 to 21,604) | 19,522 (19,224 to 20,522) | 1.03 | 183,033 | 183,033 |
| Walk 1,024 keys in order | 7,746 (7,704 to 7,802) | 7,692 (7,673 to 7,773) | 1.01 | 44,609 | 44,608 |

One row keeps a loss in some programs. A growth of 16 words with progress takes about 1.0
to 1.7 times the donor's time, depending on the program around it. In two programs the
instructions are equal within 1 percent and the ratio is 1.0 to 1.4. A third, built with one
codegen unit, gave 1.3 to 1.7, with 351 instructions against 310.

This loss is open. In the third program the compiler inlines the donor's `reserve` into the
caller and leaves the one of this crate a function of its own, which explains its additional
instructions. That is not the whole cause: the second program, built with one codegen unit
as well, inlines both and has equal instructions, and the ratio is still 1.25 to 1.36. A
caller whose vectors make many small growths measures its own growth path when it adopts the
crate. If that shows a loss, a short path of `reserve` that the compiler can inline is the
first change to try.

A second program, written apart from the first, repeated some of these ratios: 0.63 for 64
and for 1,024 buffers of 4 words, 0.57 for 8 buffers of 17 words, 0.48 for a growth of
65,536 words, 0.31 for a read of a `SharedOwned`, and 0.32 for 64 buffers of 1,024 words,
where the table has 0.13. It gave 0.94 to 1.14 for "Push 200 texts of 9 bytes" with 2.6
percent fewer instructions. The first program gave 0.93 to 1.12 with 1.5 percent more, so
that work is level. The other rows were measured by one program.

The largest gains are those of the shared buffers. The donor keeps their counts, lengths
and words in three allocations, counts twice for each clone and writes its words one by
one. Its vector grows with progress by a copy that asks before each piece.

### WebAssembly

The WebAssembly build has the base path alone. The donor's WebAssembly build has its unsafe
forms. An instruction count is the median of the differences between a run and a run with
half as many operations. A ratio is this crate to the donor.

Two programs, written apart from each other, measured every row in which this crate takes
more instructions, and agree on each loss. The figures are those of the second one. It
links the donor and this crate, runs one operation of one of them in a loop and is built
with the plain release profile. They are medians of seven differences, and of five for
"Clone an owner into a view" and "Project a view".

| Work | This crate, instructions | Donor, instructions | Ratio |
| --- | ---: | ---: | ---: |
| Project a view | 294.2 | 32.1 | 9.17 |
| Read a view | 50.8 | 6.4 | 7.97 |
| Clone an owner into a view | 234.6 | 29.8 | 7.86 |
| Clone and drop a view | 45.0 | 36.9 | 1.22 |
| Make 1,024 shared buffers of 4 words | 616,276 | 148,122 | 4.16 |
| Make 64 shared buffers of 4 words | 38,427 | 10,189 | 3.77 |
| Make 8 shared buffers of 17 words | 5,203 | 3,245 | 1.60 |
| Make 4 shared buffers of 4 words | 2,306 | 1,535 | 1.50 |
| Make 64 shared buffers of 32 words | 42,187 | 29,882 | 1.41 |
| `Shared::try_new`, 64 bytes | 490 | 208 | 2.36 |
| `SharedOwned`, 64 bytes | 507 | 220 | 2.31 |
| `Shared::get_mut` | 23.0 | 10.5 | 2.19 |
| Read a word of a `Shared` | 9.2 | 6.3 | 1.46 |
| Read a word of a `SharedOwned` | 44.9 | 37.1 | 1.21 |
| Box 64 bytes | 398 | 216 | 1.84 |
| Box 4,096 bytes | 2,133 | 1,958 | 1.09 |
| Freeze 16 words | 558 | 389 | 1.44 |
| Freeze 1,024 words | 4,693 | 4,088 | 1.15 |
| Freeze 65,536 words | 266,687 | 241,941 | 1.10 |

The greatest losses are the views. Projecting, reading or making one takes about 8 to 9
times the donor's instructions, because the base path stores the closure and selects the
part again for each borrow. A clone of a view takes 1.22 times. Then come arrays of small
shared buffers: 1,024 or 64 buffers of 4 words take 4.16 and 3.77 times, and the other
three arrays 1.41 to 1.60 times, because the base path makes two allocations for each
buffer. A new `Shared` takes 2.36 times, a new `SharedOwned` 2.31 and `Shared::get_mut`
2.19. A read of a `Shared` takes 1.46 times and a read of a `SharedOwned` 1.21. A box takes
1.84 times at 64 bytes and 1.09 at 4,096. A freeze takes 1.44 times at 16 words, 1.15 at
1,024 and 1.10 at 65,536. These are the cost of a build without unsafe code.

These are the rows in which this crate takes no more than the donor, as the first program
measured them. They are medians of nine differences, and the brackets hold the second lowest and the second
highest of the nine cycle counts. No second program repeated the cycles.

| Work | Cycles | Donor, cycles | Instructions | Donor, instructions | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| Grow 1,024 words with progress | 1,392 (1,289 to 1,429) | 1,970 (1,763 to 2,059) | 4,739 | 7,227 | 0.66 |
| Clone and drop a `Shared` | 5 (4 to 7) | 8 (6 to 8) | 24 | 34 | 0.71 |
| Clone and drop a `SharedOwned` | 6 (6 to 7) | 43 (42 to 47) | 25 | 117 | 0.21 |
| Make 64 shared buffers of 1,024 words | 45,996 (36,855 to 54,715) | 128,468 (100,251 to 228,396) | 196,024 | 859,475 | 0.23 |
| Fill a shared buffer of 17 words | 32 (27 to 36) | 103 (90 to 117) | 216 | 557 | 0.39 |
| Clone and drop a shared buffer | 3 (2 to 5) | 21 (14 to 23) | 25 | 112 | 0.22 |
| Read a word of a shared buffer | 2 (2 to 3) | 4 (3 to 4) | 16 | 22 | 0.72 |
| Push 1,024 words | 7,930 (6,064 to 9,398) | 8,020 (7,635 to 8,419) | 34,142 | 36,182 | 0.94 |
| Push 200 texts of 9 bytes | 4,943 (4,607 to 5,322) | 5,254 (3,971 to 6,399) | 22,230 | 22,390 | 0.99 |
| Push 256 words on a heap | 5,993 (4,825 to 6,832) | 6,545 (5,118 to 7,806) | 31,382 | 31,488 | 1.00 |
| Sort 256 words | 14,800 (12,989 to 16,103) | 14,311 (12,631 to 17,007) | 68,800 | 68,801 | 1.00 |
| Format a number | 170 (116 to 214) | 169 (147 to 199) | 689 | 714 | 0.97 |
| Fill a table with 1,024 keys | 283,731 (266,072 to 314,247) | 296,777 (243,004 to 305,050) | 1,298,494 | 1,298,830 | 1.00 |
| Find 1,024 keys | 68,789 (62,437 to 75,634) | 70,040 (65,809 to 72,385) | 265,848 | 265,994 | 1.00 |
| Walk 1,024 keys in order | 22,101 (21,091 to 27,271) | 22,412 (20,181 to 23,252) | 59,837 | 59,847 | 1.00 |

A view in WebAssembly is cheap to use where it is kept and borrowed once. These are the
instructions for one read of a word, measured by the second program:

| How the word is read | Instructions |
| --- | ---: |
| Project a view for each read and drop it | 413 |
| Make a view from a cloned owner for each read | 286 |
| Read a kept view that was projected from a view | 84 |
| Read a kept view that was made from the owner | 51 |
| Read through a reference held from the view | 5 |

Keep the view, and hold the reference that it gives while reading many times:

```rust
use thin_rust_allocation::Shared;

let shared = Shared::try_new([1_u64, 2, 3]).expect("memory for three words");
let view = shared.into_view(|words| words);
let words: &[u64; 3] = &view;
assert_eq!(words.iter().sum::<u64>(), 6);
```

### This crate against the standard library

"Standard" is the form of the standard library for the same work, which charges no account
and has no typed refusal: `Box::new`, `Arc`, `Vec::into_boxed_slice`, `Vec::push`,
`String::push_str` and `BTreeMap`. The crate holds its kernel.

| Work | This crate, ns | Standard, ns |
| --- | ---: | ---: |
| Box 64 bytes, `try_boxed` | 6.26 (6.17 to 6.41) | 5.68 (4.15 to 6.69) |
| Box 64 bytes, `try_boxed_one` | 6.50 (6.09 to 6.78) | 5.68 (4.15 to 6.69) |
| Share 64 bytes, `Shared` | 10.6 (8.83 to 10.9) | 14.3 (14.0 to 14.7) |
| Share 64 bytes, `SharedOwned` | 10.1 (9.48 to 10.2) | 14.3 (14.0 to 14.7) |
| Clone and drop a `Shared` | 11.8 (11.5 to 12.1) | 11.4 (10.9 to 12.4) |
| Read a word of a `Shared` | 0.36 (0.36 to 0.37) | 0.40 (0.39 to 0.55) |
| Freeze 16 words | 29.5 (29.4 to 29.7) | 39.1 (38.8 to 41.5) |
| Freeze 1,024 words | 100 (99.9 to 101) | 101 (100.0 to 103) |
| Push 1,024 words | 762 (734 to 797) | 750 (731 to 793) |
| Push 200 texts of 9 bytes | 902 (655 to 911) | 612 (584 to 659) |
| Fill a table with 1,024 keys | 55,060 (53,330 to 56,460) | 14,800 (14,600 to 14,950) |
| Find 1,024 keys | 13,060 (12,930 to 13,220) | 13,210 (9,625 to 13,670) |
| Walk 1,024 keys in order | 5,797 (5,724 to 7,165) | 591 (495 to 743) |

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), release profile, default target features, one
thread and the allocator of the GNU C library. Other work loaded it heavily, with a load
average of 34 to 60. The times are therefore higher and more scattered than on a quiet
machine, and the order of two rows whose intervals meet is not established. The
instruction counts do not depend on the load. The WebAssembly figures are for
`wasm32-unknown-unknown` in the Node.js that reports `v27.0.0-alpha.0.5.0`, with the flags
`--single-threaded --no-liftoff --no-wasm-tier-up --no-wasm-dynamic-tiering`.

The first command gives the last table. The second gives the rows of this crate for the
base path.

```sh
make bench CRATE=thin-rust-allocation
RUSTFLAGS='--cfg thin_rust_allocation_base' make bench CRATE=thin-rust-allocation
```

### Sorted tables

The `sorted 1024` rows of the baseline use 1,024 consecutive `u64` keys
starting at zero, each paired with its own value. Both builders reserve
the same number of slots. A walk sums the values of an existing table.
Times in microseconds show the median and 95 percent interval of 25 samples.
The stack comparison used a separate traversal of the bulk table with
128 local slot indices. The baseline retains the two public walks.

| Operation | Median, µs | Interval, µs |
| --- | ---: | ---: |
| Reserve and insert each pair | 121.6 | 108.9 to 144.8 |
| Build from sorted pairs | 11.46 | 10.92 to 11.81 |
| Follow parent links after insertion | 8.044 | 7.411 to 8.150 |
| Walk with a local stack | 3.645 | 3.576 to 3.663 |
| Fold consecutive slots after bulk construction | 0.963 | 0.868 to 1.097 |

The bulk table uses adjacent indices for predecessors and successors. It
needs no link cache per slot. Inserting a new key or removing a key switches
the table to parent links. Replacing a value preserves the consecutive walk.

These rows use version 0.1.1 with its workspace lockfile, one thread on the
machine above, Linux 7.3.8, Cargo 1.103.0-nightly (`27b02cce6`), the release
benchmark profile and default target features. The machine also ran other
work. The intervals describe this run only.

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
| `n` shared buffers | 2 | `1 + 2n` |
| A clone, a read, a missed projection | 0 | 0 |

- The account sees the requested layouts alone. The README lists the words beyond them for
  each shared owner. Set a limit with room for them where many small values are shared.
- Release a buffer through its account as soon as it is done, with `release_vec`,
  `release_string` or `OrderedTable::release`. `OrderedTable::clear` keeps the array.
- A `SharedView` keeps the whole value alive, however small its part is. On the kernel a
  `SharedBuffer` keeps the whole array.

## Trade-offs

- The base path keeps the value of a shared owner in storage of its own, so its refusal is
  typed in safe code. That takes a second allocation and one more pointer for each read.
- A handle has the same size on both paths, so that a limit on an array of handles refuses
  the same input. A `SharedOwned` on the base path and a `SharedView` on the kernel each
  carry one unused word for it.
- Freezing a vector with spare capacity charges both layouts, so that a refusal keeps the
  original.
- A growing vector asks for all of its progress steps before it moves. A refused step
  leaves the original complete, and the move after the last step is not interrupted.
- `OrderedTable` is slower than `BTreeMap` in the direct comparisons above. It is for a table whose
  storage must be charged and refused.
