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

The work is at most 68 steps for each byte, plus 68. A reader counts the bytes of its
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
| Two searches of the map of names of 256 bytes or more, at 160 steps each, over 256 bytes | 2 |
| Total | 68 |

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
The host load average was between 60 and 80 in the readings taken during the runs, so the
ranges are wide and neighbouring rows overlap. Each time is the median per operation, with
the low and high estimates in brackets. The allocation counts come from one counted call.
Fresh storage is created for each call; prepared storage is the storage that the previous
call left.

Documents, portable target:

| Document and form | Fresh storage | Prepared storage |
| --- | --- | --- |
| Small service file, read | 2.52 µs [2.27, 2.67]; 7 alloc, 6 resize, 1,480 B peak | 2.16 µs [2.03, 2.25]; 1 alloc, 8 B peak |
| Small, write, same output | 2.29 µs [2.13, 2.53]; 7 alloc, 6 resize, 1,352 B peak | 1.98 µs [1.82, 2.03]; 0 alloc |
| Small, rewrite (fresh: new output; prepared: same output) | 5.75 µs [5.44, 5.95]; 15 alloc, 3,120 B peak | 5.40 µs [5.08, 5.61]; 1 alloc, 8 B peak |
| 2,000 tables, read | 992 µs [971, 1,024]; 4 alloc, 34 resize, 590,016 B peak | 1.11 ms [1.04, 1.17]; 0 alloc |
| 2,000 tables, write, same output | 1.94 ms [1.89, 2.06]; 5 alloc, 35 resize | 1.73 ms [1.68, 1.82]; 0 alloc |
| 2,000 tables, rewrite (fresh: new output; prepared: same output) | 3.71 ms [3.45, 3.80]; 10 alloc, 83 resize | 3.44 ms [3.30, 3.72]; 0 alloc |
| 2,000 repeated elements, read | 1.99 ms [1.92, 2.00]; 5 alloc, 3 resize, 800 B peak | 1.64 ms [1.58, 1.78]; 0 alloc |
| 2,000 repeated elements, write, same output | 1.61 ms [1.56, 1.76]; 6 alloc, 648 B peak | 2.12 ms [1.85, 2.44]; 0 alloc |
| 2,000 repeated elements, rewrite (fresh: new output; prepared: same output) | 4.50 ms [3.61, 4.88]; 12 alloc, 132,520 B peak | 4.26 ms [3.93, 4.71]; 0 alloc |
| 50 long strings of 3.8 KB, read | 39.0 µs [36.1, 41.0]; 4 alloc, 424 B peak | 36.3 µs [35.3, 37.7]; 0 alloc |
| 50 long strings, write, same output | 44.0 µs [35.8, 45.8]; 5 alloc, 272 B peak | 39.4 µs [37.9, 47.6]; 0 alloc |
| 50 long strings, rewrite (fresh: new output; prepared: same output) | 96.2 µs [92.9, 102.2]; 10 alloc, 245,048 B peak | 86.9 µs [82.7, 91.3]; 0 alloc |
| 25 long strings with an escape, read | 37.6 µs [33.3, 40.4]; 29 alloc, 50 resize, 15,624 B peak | 38.0 µs [34.7, 43.9]; 25 alloc, 15,200 B peak |

The prepared read of repeated elements makes no allocation, and its time overlaps the fresh
read's time. The escaped strings allocate in both forms, because each decoded string with
an escape is a new `String`. A repeated array of tables with one key of 256 bytes keeps the
same storage after 1,000 elements as after 2,000, as the contract test
`a_repeated_long_name_keeps_its_storage_flat` checks.

Scanning one string value, with no allocation in any row:

| Length | Portable: 32-byte blocks (used by the reader) | Portable: byte by byte | Portable: 16 bytes one by one, then blocks | Native: blocks | Native: byte by byte | Native: 16 bytes one by one, then blocks |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 bytes | 5.60 ns [5.55, 5.69] | 3.95 ns [3.56, 4.98] | 6.09 ns [5.33, 7.56] | 11.70 ns [10.60, 12.04] | 5.41 ns [5.33, 5.74] | 9.13 ns [8.61, 9.43] |
| 12 bytes | 13.99 ns [13.15, 15.39] | 7.43 ns [6.94, 8.46] | 15.52 ns [14.05, 17.98] | 19.73 ns [16.82, 20.34] | 10.30 ns [9.64, 10.82] | 17.60 ns [15.29, 19.61] |
| 24 bytes | 33.33 ns [33.08, 33.55] | 18.72 ns [18.15, 19.16] | 35.13 ns [32.22, 36.85] | 29.13 ns [27.65, 30.21] | 18.57 ns [17.31, 18.84] | 35.10 ns [33.54, 36.30] |
| 48 bytes | 20.37 ns [18.19, 22.69] | 35.01 ns [33.84, 37.29] | 23.10 ns [19.84, 25.90] | 24.05 ns [22.61, 24.68] | 36.51 ns [36.00, 37.58] | 24.86 ns [21.74, 27.26] |
| 200 bytes | 21.09 ns [17.95, 23.00] | 146.7 ns [138.8, 151.2] | 55.37 ns [47.09, 59.87] | 22.01 ns [20.32, 24.20] | 149.0 ns [143.3, 153.4] | 53.00 ns [50.04, 58.49] |
| 4,000 bytes | 278.7 ns [256.7, 297.6] | 2,601 ns [2,573, 2,705] | 333.9 ns [307.2, 368.3] | 363.6 ns [353.6, 380.6] | 2,707 ns [2,649, 2,818] | 379.2 ns [362.1, 388.0] |

The blocks are faster than a byte loop from 48 bytes: by 1.7 times at 48 bytes on the
portable target and 1.5 times on the native target, and by 7.0 to 9.3 times at 200 and
4,000 bytes on the portable target and 6.8 to 7.4 times on the native target. Below 48 bytes
the byte loop is faster: by 1.4 to 1.9 times at 4, 12 and 24 bytes on the portable target,
and by 1.6 to 2.2 times on the native target. On the portable target the blocks are faster
than the 16-byte form at every length. On the native target the 16-byte form is faster at
4 bytes, where the ranges do not overlap, and the blocks are faster at 24 and 200 bytes,
where they do not overlap; the other lengths overlap. The reader uses the blocks. The
native and portable runs were not interleaved, and no native gain is claimed: the native
4,000-byte blocks row is 364 ns, against 279 ns in the portable run.

The reader checks every input for U+007F in one pass over all of its bytes, with no early
end. It searches for the position only when a U+007F is present, so that the admissible
start can end there. The table compares it with a search that stops at the first U+007F,
in both orders. All rows use no allocation.

| Input | Portable: search, UTF-8 first | Portable: search, U+007F first | Portable: every byte, UTF-8 first (used by the reader) | Native: search, UTF-8 first | Native: search, U+007F first | Native: every byte, UTF-8 first |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 bytes of ASCII | 31.09 ns [29.94, 34.44] | 32.35 ns [28.94, 35.98] | 16.60 ns [15.59, 16.83] | 38.43 ns [36.90, 39.31] | 36.90 ns [35.12, 37.74] | 13.68 ns [12.88, 15.18] |
| ASCII, 60,000 bytes | 23.61 µs [22.56, 24.63] | 22.05 µs [21.28, 24.17] | 2.52 µs [2.40, 2.72] | 24.57 µs [23.73, 25.41] | 25.89 µs [25.11, 27.78] | 2.86 µs [2.73, 3.05] |
| Mixed text | 59.65 µs [52.15, 74.51] | 48.18 µs [43.22, 49.43] | 29.93 µs [28.59, 35.73] | 65.32 µs [59.04, 70.66] | 71.93 µs [69.19, 75.62] | 52.06 µs [47.91, 54.64] |
| ASCII, last character not ASCII | 21.31 µs [20.77, 22.23] | 21.11 µs [19.47, 22.67] | 1.80 µs [1.78, 1.95] | 25.78 µs [23.71, 27.70] | 25.00 µs [24.29, 25.76] | 2.88 µs [2.69, 3.01] |

On each ASCII input the every-byte check's range is below the search's range on both
targets. On mixed text the every-byte check's range is below the ranges of both search
orders on both targets. The UTF-8 check is a separate pass: safe code must validate every
byte to produce a `&str`, so no ASCII-only pass can replace it.

Capacity kept after one document, which `capacity_bytes` reports: reader 1,472 bytes for
the small document, 590,016 for 2,000 tables, 800 for repeated elements and 424 for long
strings; writer 1,352, 589,872, 648 and 272.

## Minimum memory

- Set `retained_bytes` to the names that your format can define. Each one takes its bytes,
  one entry and at most one branch. On a 64-bit host the two take less than 128 bytes
  together, before the spare capacity of the vectors.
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

- Names of 256 bytes or more are reused through a map keyed by length. `capacity_bytes`
  counts each of its entries at a fixed size, so it estimates the map's nodes.
- The storage of an earlier element of an array of tables is reused by the next element,
  but the vectors keep their capacity until the reader, the writer or their scratch is
  dropped.
- An error costs one more pass over the input before it, to count lines and characters.
- A reader takes the input as one slice and accepts no further pieces. Hold the whole
  document in memory before you start.
- The bound on the work holds for every input. A hash table could be faster on large
  tables of short names and would need protection from chosen names.
- The 32-byte blocks are slower than a byte loop for strings of 4 to 24 bytes, by 1.4 to
  1.9 times on the portable target and 1.6 to 2.2 times on the native target, in the
  measurement above. The reader uses the blocks for every length; a choice by length is
  not implemented.
- The crate has no unsafe code and no vector kernels of its own.
