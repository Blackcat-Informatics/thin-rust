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
- A clone of a shared value or a shared buffer is one atomic addition and allocates
  nothing.
- `OrderedTable` stores its nodes in one array and reuses the slots of removed entries.

## Opt-in

- Reserve a known size once with `Memory::reserve`. A growth can copy the vector, and
  the account carries both layouts until it is complete.
- Give `Memory::boxed_slice` a vector of exact capacity. A vector with spare capacity is
  copied into a second buffer.
- Take `try_boxed_one` in place of `try_boxed` where a `Box<[T; 1]>` serves. It makes one
  allocation and has no case that stops the process.
- Read a part of a `Shared` directly where the owner is at hand. A `SharedView` calls its
  closure for each borrow, and a nested view calls one for each level.
- Keep the reference that a `Deref` gives for the length of a loop, so that the owner is
  followed once.
- Leave `Admission::progress_enabled` false where nothing can cancel the work. A growth
  with progress always takes a second buffer.
- Take `bounded_growth_capacity` for a vector as large as a whole data set. It copies more
  often and holds less.

## Maximum throughput

The table gives medians for one operation of the benchmark of this crate, with the
95 percent interval in brackets. "Standard" is the form of the standard library for the
same work, which charges no account and has no typed refusal. A value has 64 bytes and a
word 8.

| Work | This crate | Standard |
| --- | --- | --- |
| Box a value, `try_boxed` | 21.8 ns (20.7 to 24.1) | 9.1 ns (7.9 to 10.9) |
| Box a value, `try_boxed_one` | 27.8 ns (23.7 to 49.1) | – |
| Share a value, `Shared` | 23.1 ns (22.4 to 26.5) | 28.4 ns (25.0 to 36.4) |
| Share a value, `SharedOwned` | 20.7 ns (20.1 to 23.4) | – |
| Clone and drop, `Shared` | 29.4 ns (23.2 to 33.3) | 28.4 ns (22.9 to 35.2) |
| Clone and drop, `SharedOwned` | 12.5 ns (11.9 to 16.8) | – |
| Read one word, `Shared` | 1.2 ns (1.1 to 1.7) | 1.0 ns (0.8 to 1.3) |
| Read one word, `SharedOwned` | 2.9 ns (2.3 to 3.4) | – |
| Read one word, `SharedView` | 3.6 ns (3.2 to 4.8) | – |
| Freeze 16 words with spare capacity | 136 ns (54 to 157) | 33 ns (24 to 40) |
| Freeze 1,024 words with spare capacity | 849 ns (745 to 1,096) | 74 ns (68 to 86) |
| Freeze 65,536 words with spare capacity | 64.5 µs (52.7 to 70.9) | 0.11 µs (0.10 to 0.14) |
| Push 1,024 words | 1.80 µs (1.50 to 2.03) | 1.45 µs (1.30 to 1.62) |
| Make 8 shared buffers of 17 words | 241 ns (235 to 265) | – |
| Fill a shared buffer of 17 words | 21.2 ns (17.8 to 22.4) | – |
| Fill a table with 1,024 keys | 113 µs (99 to 121) | 31.0 µs (30.0 to 32.2) |
| Find 1,024 keys | 24.8 µs (24.2 to 25.2) | 19.4 µs (17.0 to 24.3) |
| Walk 1,024 keys in order | 9.6 µs (8.9 to 11.1) | 1.3 µs (1.3 to 1.6) |

The standard forms are `Box::new`, `Arc`, `Vec::into_boxed_slice`, `Vec::push` and
`BTreeMap`. `Vec::into_boxed_slice` shrinks the buffer in place, where this crate copies
into a second one that it can refuse with a typed error.

A growth to twice the capacity charges both layouts. With progress it moves the vector to
a second buffer. Without progress the allocator can extend the buffer or move it:

| Growth | With progress | Without progress |
| --- | --- | --- |
| 16 words | 102 ns (85 to 134) | 78 ns (72 to 103) |
| 1,024 words | 2.00 µs (1.55 to 2.28) | 2.19 µs (1.80 to 2.34) |
| 65,536 words | 108 µs (92 to 125) | 158 µs (140 to 179) |

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), release profile, default target features, one
thread. Other work loaded it heavily, with a load average of 60 to 87. The times are
therefore higher and more scattered than on a quiet machine, and the order of two rows
whose intervals meet is not established. WebAssembly was not measured.

```sh
make bench CRATE=thin-rust-allocation
```

## Minimum memory

- `tests/allocations.rs` holds the number of allocations of every operation. A charged
  buffer takes one, and a `Shared` two: the value and a control block of three words.
- `try_boxed` asks for the layout of its value twice, one after the other. Its peak is one
  value.
- The account sees the requested layouts alone. The README lists the words beyond them for
  each shared owner. Set a limit with room for them where many small values are shared.
- Release a buffer through its account as soon as it is done, with `release_vec`,
  `release_string` or `OrderedTable::release`. `OrderedTable::clear` keeps the array.
- A `SharedView` keeps the whole value alive, however small its part is.

## Trade-offs

- The value of a shared owner stands in storage of its own, so its refusal is typed. That
  takes a second allocation and one more pointer to follow for each read.
- Freezing a vector with spare capacity copies it, so that a refusal keeps the original.
  The copy needs both buffers at once, and both are charged.
- A moved vector asks for all of its progress steps before it copies. A refused step
  leaves the original complete, and the copy after the last step is not interrupted.
- `OrderedTable` is slower than `BTreeMap` in every row above. It is for a table whose
  storage must be charged and refused.
