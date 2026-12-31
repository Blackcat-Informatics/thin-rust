<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-toml`

## Resources

The reader borrows the input. The source text of an event is part of it, and so is
`Located::text` unless the source has an escape, which makes a new string. The reader
stores the names that the document has defined, a record for each open array or inline
table, and the segments of the current header or key. `retained_bytes` bounds the names,
although a step that goes over it stores the rest of its key before it fails. `depth`
bounds the open containers. `input_bytes` bounds the segments and the decoded strings.
The writer appends to a `String` of the caller, up to `output_bytes`. It stores names and
open containers under its own `retained_bytes` and `depth`.

## Automatic

- Comments and strings are searched for delimiters and control characters in blocks
  of 32 bytes. One pass over the whole input checks UTF-8, and a second one tests every
  byte for U+007F, which no part of TOML admits.
- Text is copied only from the first escape of a string on.
- The names of one table form a binary tree that branches at the first bit in which two
  names differ. There is no hash, so no choice of names makes a lookup slow.
- The names of an inline table are dropped when it closes. A long array of small
  inline tables holds the names of one at a time.
- Open containers and tables lie in vectors and refer to one another by index. Reading,
  writing and dropping do not recurse.

### Bound on the work

The work is at most 67 steps for each byte, plus 67. A reader counts the bytes of its
input. A writer counts the bytes of its output and, if it refuses an event, those of the
source text of that event. A step is one byte examined, compared or copied,
one branch of a name tree, one event or one call of a scanner. A unit test counts the
steps on many keys, long dotted keys, deep nesting and other hostile documents, and
compares them with this bound. A second one does so for long events that a writer
refuses.

The bound follows from the most that one byte can cost:

| Work of the reader | Steps for each byte |
| --- | ---: |
| The passes over the whole input: UTF-8, the U+007F test, a search when a U+007F is present, and a UTF-8 start when the input is not UTF-8 | 4 |
| Steps and returned events, each of which has a byte of its own | 1 |
| Blank space: one step for each blank, and at most two calls for each other byte | 3 |
| The line and the column of an error, once | 2 |
| Search in strings and comments | 34 |
| Decoding of a string: one step to examine and one to copy | 2 |
| Lookup and storage of a name | 20 |
| Unused bytes reserved after a name of 64 bytes or more | 1 |
| Total | 67 |

- **Search:** a call costs one step. If it starts at a plain byte it also costs the
  length of the run, and at most 64 more because the last block of 32 bytes is read
  twice. Such a run and the delimiter that starts or ends it take at least two bytes, so
  the 64 steps are 32 for each byte. The length and the call add one each.
- **Name:** take a decoded name of `L` bytes. Each byte has nine positions in the tree:
  whether it exists, and its eight bits. The positions on one path only rise. The
  lookup stops at the first one after the end of the name, so it takes at most
  `9L + 2` steps. The comparison takes at most `L + 1`, the way to the place of a new
  name at most `9L`, and the copy `L`. The sum is `20L + 3`. A quoted segment has
  two bytes more than its name, which cover the 3. A bare segment has none of the 36
  steps for strings, which cover it and the two steps for each byte of its scan.
- **Release:** a name takes at most three steps when it is freed, and a header one. The two
  bytes that a quoted name adds, or the steps for strings that a bare name does not use,
  cover them too.
- **Unused bytes:** a name of 64 bytes or more reserves its length rounded up to one of
  four sizes for each doubling, which adds less than a quarter of the name.
- **Other scalars:** each byte is examined a small fixed number of times and has none of
  the steps for strings and names, which cover it.

A writer checks each source text as a reader does, and its output holds that text. It has
no place to count and no blank space to skip. That leaves more than the three
steps that it needs to write a byte, copy a name and take an event. The writer checks
the source text before the limits, so a refused event costs its whole text although it
writes nothing. A small `output_bytes` does not bound that work: bound the text of an event
before you send it. Calls after a refusal do no work.

## Opt-in

- Pass the storage of one document to the next when you read or write many:
  `Reader::into_scratch` to `Reader::new_in`, and `Writer::finish_into` to
  `Writer::new_in`. A document that fits in it then allocates only decoded text and
  output.
- Set `ReadLimits::scalar_bytes` to the longest value of your format. A longer value is
  then an error and never reaches you. The reader still scans it to its end.
- Stop calling the reader when you have what you need. `Reader::new` has then passed over
  the whole input for UTF-8 and U+007F, and nothing else of the rest was read.

## Maximum throughput

- Give the reader the whole document as one slice.
- Take `Located::text` instead of decoding the source again. Move it out of the event to
  keep an owned string without a copy.
- Reserve room in the output `String` before you pass it to `Writer::new`, so that it grows
  less often. To rewrite a document, start with the length of the input. The output can be
  longer than that, because the writer has its own layout.
- Write a string that needs no escape as it is. Call `push_string` for unknown text.

No comparison with another implementation is recorded.

Measured with `cargo bench -p thin-rust-toml --bench thin-rust-toml-baseline` on an AMD
Ryzen AI Max+ 395 with 32 logical CPUs, using rustc 1.103.0-nightly (47a8f579a,
2026-12-20). The portable figures use the default target. The native figures come from a
separate run with `RUSTFLAGS="-C target-cpu=native"`, and the two runs are not interleaved.
The host load average was between 31 and 48 in the readings taken before and after the runs,
so the ranges are wide and neighbouring rows overlap. Each time is the median per operation, with
the low and high estimates in brackets. The allocation counts come from one counted call.
Fresh storage is created for each call; prepared storage is the storage that the previous
call left.

Documents, portable target:

| Document and form | Fresh storage | Prepared storage |
| --- | --- | --- |
| Small service file, read | 3.73 µs [3.38, 4.10]; 7 alloc, 6 resize, 1,480 B peak | 3.23 µs [2.82, 3.37]; 1 alloc, 8 B peak |
| Small, write, same output | 3.75 µs [3.16, 3.93]; 7 alloc, 6 resize, 1,352 B peak | 2.90 µs [2.47, 3.26]; 0 alloc |
| Small, rewrite (fresh: new output; prepared: same output) | 8.84 µs [7.62, 9.39]; 15 alloc, 3,120 B peak | 7.74 µs [7.43, 8.36]; 1 alloc, 8 B peak |
| 2,000 tables, read | 1.45 ms [1.39, 1.53]; 4 alloc, 34 resize, 590,016 B peak | 1.40 ms [1.34, 1.50]; 0 alloc |
| 2,000 tables, write, same output | 1.80 ms [1.65, 2.01]; 5 alloc, 35 resize | 1.68 ms [1.52, 1.84]; 0 alloc |
| 2,000 tables, rewrite (fresh: new output; prepared: same output) | 3.97 ms [3.72, 4.18]; 10 alloc, 83 resize | 3.53 ms [3.35, 3.58]; 0 alloc |
| 2,000 repeated elements, read | 1.94 ms [1.86, 2.00]; 5 alloc, 3 resize, 800 B peak | 1.89 ms [1.83, 1.96]; 0 alloc |
| 2,000 repeated elements, write, same output | 1.97 ms [1.86, 2.38]; 6 alloc, 648 B peak | 2.23 ms [2.12, 2.34]; 0 alloc |
| 2,000 repeated elements, rewrite (fresh: new output; prepared: same output) | 4.81 ms [4.55, 5.29]; 12 alloc, 132,520 B peak | 5.02 ms [4.74, 5.27]; 0 alloc |
| 50 long strings of 3.8 KB, read | 44.44 µs [43.68, 47.71]; 4 alloc, 424 B peak | 41.73 µs [38.04, 44.38]; 0 alloc |
| 50 long strings, write, same output | 45.56 µs [43.14, 48.63]; 5 alloc, 272 B peak | 49.95 µs [46.64, 53.64]; 0 alloc |
| 50 long strings, rewrite (fresh: new output; prepared: same output) | 96.70 µs [92.94, 105.4]; 10 alloc, 245,048 B peak | 94.16 µs [87.06, 101.5]; 0 alloc |
| 25 long strings with an escape, read | 42.16 µs [39.56, 44.19]; 29 alloc, 50 resize, 15,624 B peak | 37.36 µs [32.72, 40.21]; 25 alloc, 15,200 B peak |

The prepared read of repeated elements makes no allocation, and its time overlaps the fresh
read's time. The escaped strings allocate in both forms, because each decoded string with
an escape is a new `String`. A repeated array of tables with one key of 256 bytes keeps the
same storage after 1,000 elements as after 2,000, as the contract test
`a_repeated_element_keeps_its_storage_flat` checks. It also checks 63, 64, 65, 255 and
257 bytes.

Scanning one string value, with no allocation in any row:

| Length | Portable: 32-byte blocks (used by the reader) | Portable: byte by byte | Portable: 16 bytes one by one, then blocks | Native: blocks | Native: byte by byte | Native: 16 bytes one by one, then blocks |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 bytes | 7.05 ns [6.18, 7.69] | 4.28 ns [3.68, 4.67] | 5.76 ns [5.24, 6.66] | 7.05 ns [6.58, 8.55] | 5.80 ns [5.35, 6.23] | 8.04 ns [7.60, 8.50] |
| 12 bytes | 13.11 ns [12.11, 16.36] | 9.28 ns [7.74, 11.08] | 17.95 ns [16.96, 20.04] | 13.37 ns [11.94, 15.66] | 8.59 ns [7.30, 9.41] | 14.95 ns [12.56, 17.35] |
| 24 bytes | 22.73 ns [18.34, 24.40] | 16.49 ns [12.80, 18.41] | 33.02 ns [30.44, 35.41] | 15.61 ns [14.29, 23.58] | 10.26 ns [9.49, 11.54] | 18.59 ns [17.83, 18.98] |
| 48 bytes | 14.98 ns [13.73, 16.59] | 35.13 ns [32.97, 36.02] | 27.28 ns [25.78, 28.62] | 11.40 ns [9.96, 12.49] | 24.73 ns [23.60, 25.52] | 18.31 ns [17.55, 18.97] |
| 200 bytes | 22.42 ns [19.35, 26.28] | 159.6 ns [149.3, 166.0] | 54.56 ns [49.62, 58.49] | 13.78 ns [12.55, 16.97] | 91.62 ns [89.65, 112.0] | 29.82 ns [25.68, 39.11] |
| 4,000 bytes | 275.8 ns [264.4, 316.1] | 2.26 µs [2.06, 2.40] | 331.3 ns [300.2, 371.5] | 239.9 ns [207.5, 257.1] | 1.81 µs [1.64, 1.99] | 267.4 ns [231.4, 298.0] |

The blocks are faster than a byte loop from 48 bytes: by 2.3 times at 48 bytes on the
portable target and 2.2 times on the native target, and by 7.1 to 8.2 times at 200 and
4,000 bytes on the portable target and 6.6 to 7.6 times on the native target. At 4, 12 and
24 bytes the byte loop is faster: by 1.4 to 1.6 times on the portable target and by 1.2 to
1.6 times on the native target. The blocks are faster than the 16-byte form, with ranges
that do not overlap, at 12, 24, 48 and 200 bytes on the portable target and at 48 and 200
bytes on the native target. The other lengths overlap. The reader uses the blocks. The
native and portable runs were not interleaved, and no native gain is claimed.

The reader checks every input for U+007F in one pass over all of its bytes, with no early
end. It searches for the position only when a U+007F is present, so that the admissible
start can end there. The table compares it with a search that stops at the first U+007F,
in both orders. All rows use no allocation.

| Input | Portable: search, UTF-8 first | Portable: search, U+007F first | Portable: every byte, UTF-8 first (used by the reader) | Native: search, UTF-8 first | Native: search, U+007F first | Native: every byte, UTF-8 first |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 bytes of ASCII | 32.49 ns [28.95, 35.29] | 25.01 ns [24.34, 28.88] | 8.64 ns [8.18, 11.52] | 26.91 ns [26.67, 28.68] | 27.88 ns [25.59, 29.99] | 11.76 ns [9.85, 12.96] |
| ASCII, 60,000 bytes | 18.76 µs [17.19, 21.25] | 15.92 µs [15.40, 18.51] | 1.98 µs [1.57, 2.47] | 23.70 µs [18.32, 25.85] | 17.24 µs [17.01, 17.73] | 2.06 µs [1.92, 2.66] |
| Mixed text | 37.52 µs [35.54, 43.91] | 40.73 µs [38.39, 42.56] | 30.94 µs [27.92, 35.15] | 54.60 µs [47.94, 62.51] | 53.22 µs [46.87, 63.53] | 31.99 µs [28.35, 37.65] |
| ASCII, last character not ASCII | 17.30 µs [14.61, 19.20] | 17.45 µs [16.22, 18.58] | 1.58 µs [1.48, 1.71] | 20.75 µs [18.26, 22.47] | 17.28 µs [16.88, 19.94] | 2.46 µs [2.10, 2.79] |

On each ASCII input the every-byte check's range is below the search's range on both
targets. On mixed text the every-byte check's range is below the ranges of both search
orders on both targets. The UTF-8 check is a separate pass: safe code must validate every
byte to produce a `&str`, so no ASCII-only pass can replace it.

Capacity kept after one document, which `capacity_bytes` reports: reader 1,472 bytes for
the small document, 590,016 for 2,000 tables, 800 for repeated elements and 424 for long
strings; writer 1,352, 589,872, 648 and 272.

## Minimum memory

- Set `retained_bytes` to the names that your format can define. Each one takes its bytes,
  one entry and at most one branch. A name of 64 bytes or more also reserves up to a
  quarter of its length, which `retained_bytes` does not count and `capacity_bytes` does.
  On a 64-bit host the entry and the branch take less than 128 bytes together, before the
  spare capacity of the vectors.
- Set `depth` to the deepest nesting of arrays and inline tables in your format. One `[`
  opens a level, so a few hundred bytes of input can nest a few hundred deep.
- A key with many segments is held as a whole until its events are returned. The limits
  `input_bytes` and `events` bound it.
- A reader or a writer keeps the storage of its names until you drop it or take it back as
  a scratch. The names of an inline table and those of an earlier element of an array of
  tables make room for later ones.
- A scratch has room for the largest document that it served. `capacity_bytes` counts it,
  and `release_capacity` gives it back.
- A repeated array of tables with two keys takes the same storage for every element. After
  1,000 elements the names take 14 bytes, the index 4 entries and 1 branch.

## Trade-offs

- A freed name makes room for a later one of the same length below 64 bytes, and of the
  same size class from there on. The lists of freed names are a table of fixed size in
  each reader, writer and scratch: 293 entries, or 4,688 bytes on a 64-bit host. It
  lies inside the value and not in an allocation, so `capacity_bytes` leaves it out. No
  choice of names makes it grow, and a reset takes the same time for all of them.
- The storage of an earlier element of an array of tables is reused by the next element,
  but the vectors keep their capacity until the reader, the writer or their scratch is
  dropped.
- An error costs one more pass over the input before it, to count lines and characters.
- A reader takes the input as one slice and accepts no further pieces. Hold the whole
  document in memory before you start.
- The bound on the work holds for every input. A hash table could be faster on large
  tables of short names and would need protection from chosen names.
- The 32-byte blocks are slower than a byte loop for strings of 4 to 24 bytes, by 1.4 to
  1.6 times on the portable target and 1.2 to 1.6 times on the native target, in the
  measurement above. The reader uses the blocks for every length; a choice by length is
  not implemented.
- The crate has no unsafe code and no vector kernels of its own.
