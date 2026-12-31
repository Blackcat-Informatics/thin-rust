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

The work is at most 66 steps for each byte, plus 66. A reader counts the bytes of its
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
| Total | 66 |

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
| Small service file, read | 2.99 µs [2.92, 3.39]; 7 alloc, 6 resize, 1,480 B peak | 2.67 µs [2.50, 2.72]; 1 alloc, 8 B peak |
| Small, write, same output | 2.85 µs [2.68, 3.00]; 7 alloc, 6 resize, 1,352 B peak | 2.54 µs [2.40, 3.37]; 0 alloc |
| Small, rewrite (fresh: new output; prepared: same output) | 8.58 µs [8.22, 9.10]; 15 alloc, 3,120 B peak | 7.09 µs [6.12, 7.56]; 1 alloc, 8 B peak |
| 2,000 tables, read | 1.45 ms [1.40, 1.59]; 4 alloc, 34 resize, 590,016 B peak | 1.27 ms [1.22, 1.33]; 0 alloc |
| 2,000 tables, write, same output | 1.65 ms [1.50, 1.76]; 5 alloc, 35 resize | 1.23 ms [1.20, 1.37]; 0 alloc |
| 2,000 tables, rewrite (fresh: new output; prepared: same output) | 2.92 ms [2.79, 3.04]; 10 alloc, 83 resize | 2.62 ms [2.57, 2.66]; 0 alloc |
| 2,000 repeated elements, read | 1.57 ms [1.56, 1.59]; 5 alloc, 3 resize, 800 B peak | 1.56 ms [1.55, 1.56]; 0 alloc |
| 2,000 repeated elements, write, same output | 1.64 ms [1.58, 1.88]; 6 alloc, 648 B peak | 1.72 ms [1.62, 1.90]; 0 alloc |
| 2,000 repeated elements, rewrite (fresh: new output; prepared: same output) | 3.42 ms [3.32, 4.00]; 12 alloc, 132,520 B peak | 3.82 ms [3.48, 4.28]; 0 alloc |
| 50 long strings of 3.8 KB, read | 30.2 µs [24.2, 31.7]; 4 alloc, 424 B peak | 25.5 µs [24.6, 28.8]; 0 alloc |
| 50 long strings, write, same output | 25.6 µs [25.0, 30.3]; 5 alloc, 272 B peak | 25.0 µs [24.7, 25.7]; 0 alloc |
| 50 long strings, rewrite (fresh: new output; prepared: same output) | 52.4 µs [50.0, 55.9]; 10 alloc, 245,048 B peak | 51.3 µs [50.1, 55.1]; 0 alloc |
| 25 long strings with an escape, read | 22.9 µs [22.2, 23.6]; 29 alloc, 50 resize, 15,624 B peak | 24.1 µs [22.5, 24.6]; 25 alloc, 15,200 B peak |

The prepared read of repeated elements makes no allocation, and its time overlaps the fresh
read's time. The escaped strings allocate in both forms, because each decoded string with
an escape is a new `String`.

Scanning one string value, with no allocation in any row:

| Length | Portable: 32-byte blocks (used by the reader) | Portable: byte by byte | Portable: 16 bytes one by one, then blocks | Native: blocks | Native: byte by byte | Native: 16 bytes one by one, then blocks |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 bytes | 6.00 ns [5.83, 6.92] | 4.19 ns [4.04, 4.58] | 6.33 ns [6.19, 7.19] | 6.15 ns [5.15, 7.43] | 3.29 ns [3.20, 3.44] | 5.05 ns [4.96, 5.13] |
| 12 bytes | 12.43 ns [11.08, 15.38] | 7.77 ns [6.82, 8.93] | 15.17 ns [14.65, 16.63] | 10.46 ns [9.81, 13.65] | 7.22 ns [6.26, 9.25] | 12.47 ns [11.42, 15.27] |
| 24 bytes | 18.65 ns [17.85, 19.46] | 14.02 ns [12.84, 14.89] | 23.80 ns [23.08, 26.00] | 14.92 ns [14.05, 19.68] | 12.96 ns [10.94, 13.39] | 20.46 ns [19.38, 23.22] |
| 48 bytes | 14.46 ns [13.31, 17.34] | 37.19 ns [36.10, 37.62] | 26.36 ns [25.55, 28.25] | 12.31 ns [11.98, 15.08] | 26.48 ns [25.19, 28.68] | 19.53 ns [18.87, 20.85] |
| 200 bytes | 20.19 ns [18.84, 22.02] | 134.5 ns [131.4, 138.6] | 44.39 ns [42.37, 46.88] | 17.20 ns [15.07, 18.87] | 138.1 ns [126.0, 153.3] | 43.17 ns [40.41, 47.73] |
| 4,000 bytes | 264.0 ns [254.3, 275.6] | 2,197 ns [2,143, 2,260] | 303.0 ns [280.4, 321.5] | 350.2 ns [317.2, 360.3] | 2,411 ns [2,331, 2,613] | 273.7 ns [263.2, 342.3] |

The blocks are faster than a byte loop from 48 bytes: by 2.6 times at 48 bytes and by 6 to
8 times at 200 and 4,000 bytes, on both targets. Below 48 bytes the byte loop is faster,
by 1.3 to 1.6 times at 12 and 24 bytes and by about 1.4 times at 4 bytes on the portable
target. The 16-byte form is not established as better than the blocks: in this run the
blocks are faster at every length on the portable target, and the earlier run had the
16-byte form faster at some lengths. The ranges of the two forms overlap at 4 bytes. The
reader uses the blocks. Within these ranges the native rows give the same order as the
portable rows, and no native gain is claimed: the native 4,000-byte blocks row is 350 ns,
against 264 ns in the portable run, and the runs were not interleaved.

The reader checks every input for U+007F in one pass over all of its bytes, with no early
end. It searches for the position only when a U+007F is present, so that the admissible
start can end there. The table compares it with a search that stops at the first U+007F,
in both orders. All rows use no allocation.

| Input | Portable: search, UTF-8 first | Portable: search, U+007F first | Portable: every byte, UTF-8 first (used by the reader) | Native: search, UTF-8 first | Native: search, U+007F first | Native: every byte, UTF-8 first |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 bytes of ASCII | 24.20 ns [22.06, 25.49] | 25.30 ns [22.34, 27.55] | 9.59 ns [7.86, 10.04] | 35.06 ns [30.67, 39.32] | 47.19 ns [45.43, 48.41] | 18.70 ns [18.26, 20.48] |
| ASCII, 60,000 bytes | 15.85 µs [14.27, 17.08] | 17.86 µs [15.48, 18.72] | 1.84 µs [1.75, 1.92] | 23.95 µs [23.02, 24.84] | 21.61 µs [21.27, 23.81] | 2.18 µs [2.07, 2.28] |
| Mixed text | 35.78 µs [32.63, 42.08] | 37.49 µs [34.11, 42.68] | 27.00 µs [24.70, 30.97] | 47.49 µs [43.07, 51.02] | 40.83 µs [37.20, 45.11] | 24.84 µs [22.76, 27.47] |
| ASCII, last character not ASCII | 13.21 µs [12.63, 14.53] | 17.75 µs [17.03, 19.86] | 1.77 µs [1.75, 2.04] | 16.02 µs [14.10, 17.11] | 17.02 µs [14.53, 20.30] | 1.61 µs [1.55, 1.74] |

On each ASCII input the every-byte check's range is below the search's range on both targets.
On mixed text the ranges of the two search orders overlap, and the every-byte check's range
lies below both. The UTF-8 check is a separate pass: safe code must validate every byte to
produce a `&str`, so no ASCII-only pass can replace it.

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

- A name of 256 bytes or more is not reused. A repeated array of tables whose keys are that
  long keeps the names of each later element, which count against `retained_bytes`.
- The storage of an earlier element of an array of tables is reused by the next element,
  but the vectors keep their capacity until the reader, the writer or their scratch is
  dropped.
- An error costs one more pass over the input before it, to count lines and characters.
- A reader takes the input as one slice and accepts no further pieces. Hold the whole
  document in memory before you start.
- The bound on the work holds for every input. A hash table could be faster on large
  tables of short names and would need protection from chosen names.
- The 32-byte blocks are slower than a byte loop for strings of 4 to 24 bytes, by 1.9 to
  3.6 times in the measurement above. The reader uses the blocks for every length; a
  choice by length is not implemented.
- The crate has no unsafe code and no vector kernels of its own.
