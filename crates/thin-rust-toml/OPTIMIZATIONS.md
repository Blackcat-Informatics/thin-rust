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

The work is at most 65 steps for each byte, plus 65. A reader counts the bytes of its
input. A writer counts the bytes of its output and, if it refuses an event, those of the
source text of that event. A step is one byte examined, compared or copied,
one branch of a name tree, one event or one call of a scanner. A unit test counts the
steps on many keys, long dotted keys, deep nesting and other hostile documents, and
compares them with this bound. A second one does so for long events that a writer
refuses.

The bound follows from the most that one byte can cost:

| Work of the reader | Steps for each byte |
| --- | ---: |
| The passes over the whole input: one for U+007F and one for UTF-8, or two if that fails | 3 |
| Steps and returned events, each of which has a byte of its own | 1 |
| Blank space: one step for each blank, and at most two calls for each other byte | 3 |
| The line and the column of an error, once | 2 |
| Search in strings and comments | 34 |
| Decoding of a string: one step to examine and one to copy | 2 |
| Lookup and storage of a name | 20 |
| Total | 65 |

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
separate run with `RUSTFLAGS="-C target-cpu=native"`. The host load average was 52 to 77
during the runs, so the ranges are wide and neighbouring rows overlap. Each time is the
median per operation, with the low and high estimates in brackets. The allocation counts
come from one counted call. Fresh storage is created for each call; prepared storage is
the storage that the previous call left.

Documents, portable target:

| Document and form | Fresh storage | Prepared storage |
| --- | --- | --- |
| Small service file, read | 2.14 µs [1.90, 2.27]; 8 alloc, 6 resize, 1,544 B peak | 1.84 µs [1.80, 1.92]; 1 alloc, 8 B peak |
| Small, write, same output | 3.43 µs [3.31, 3.58]; 8 alloc, 6 resize, 1,416 B peak | 3.01 µs [2.87, 3.10]; 0 alloc |
| Small, rewrite (fresh: new output; prepared: same output) | 7.59 µs [7.42, 7.68]; 17 alloc, 3,248 B peak | 6.63 µs [5.92, 7.24]; 1 alloc, 8 B peak |
| 2,000 tables, read | 1.52 ms [1.50, 1.56]; 4 alloc, 34 resize, 590,016 B peak | 1.45 ms [1.44, 1.47]; 0 alloc |
| 2,000 tables, write, same output | 2.09 ms [2.05, 2.13]; 5 alloc, 35 resize | 1.85 ms [1.82, 1.93]; 0 alloc |
| 2,000 tables, rewrite (fresh: new output; prepared: same output) | 3.91 ms [3.85, 4.01]; 10 alloc, 83 resize | 3.68 ms [3.59, 3.76]; 0 alloc |
| 2,000 repeated elements, read | 2.10 ms [2.07, 2.18]; 6 alloc, 3 resize, 864 B peak | 2.06 ms [2.02, 2.11]; 0 alloc |
| 2,000 repeated elements, write, same output | 2.38 ms [2.29, 2.55]; 7 alloc, 712 B peak | 2.46 ms [2.25, 2.64]; 0 alloc |
| 2,000 repeated elements, rewrite (fresh: new output; prepared: same output) | 4.78 ms [4.59, 4.96]; 14 alloc, 132,648 B peak | 4.27 ms [4.08, 4.53]; 0 alloc |
| 50 long strings of 3.8 KB, read | 35.9 µs [34.6, 37.2]; 5 alloc, 488 B peak | 39.1 µs [38.3, 40.2]; 0 alloc |
| 50 long strings, write, same output | 48.9 µs [47.7, 51.4]; 6 alloc, 336 B peak | 46.0 µs [44.7, 47.4]; 0 alloc |
| 50 long strings, rewrite (fresh: new output; prepared: same output) | 95.8 µs [91.3, 96.9]; 12 alloc, 245,176 B peak | 88.4 µs [84.6, 93.3]; 0 alloc |
| 25 long strings with an escape, read | 42.1 µs [40.6, 43.2]; 30 alloc, 50 resize, 15,688 B peak | 42.6 µs [40.8, 43.2]; 25 alloc, 15,200 B peak |

The prepared read of repeated elements makes no allocation. Its time and the fresh read's
time overlap. The escaped strings allocate in both forms, because each decoded string with
an escape is a new `String`.

Scanning one string value, portable target, with no allocation in any row:

| Length | 32-byte blocks (used by the reader) | Byte by byte | 16 bytes one by one, then blocks |
| --- | ---: | ---: | ---: |
| 4 bytes | 11.87 ns [9.77, 12.69] | 3.29 ns [3.14, 3.52] | 5.37 ns [5.23, 5.63] |
| 12 bytes | 12.43 ns [11.44, 12.89] | 6.70 ns [6.50, 7.66] | 12.81 ns [11.76, 14.18] |
| 24 bytes | 25.52 ns [24.21, 26.63] | 13.60 ns [12.21, 14.60] | 22.99 ns [22.24, 24.56] |
| 48 bytes | 15.50 ns [15.17, 16.63] | 23.08 ns [22.44, 24.23] | 12.05 ns [11.67, 12.59] |
| 200 bytes | 11.07 ns [10.80, 11.59] | 81.78 ns [77.76, 87.43] | 21.88 ns [21.47, 22.31] |
| 4,000 bytes | 163.0 ns [158.2, 167.7] | 1,237 ns [1,198, 1,278] | 175.1 ns [172.0, 181.5] |

The blocks are faster than a byte loop from 48 bytes: by 1.5 times at 48 bytes and by about
7 times at 200 and 4,000 bytes. Below 48 bytes the byte loop is faster, by 1.9 times at 12
and 24 bytes and 3.6 times at 4 bytes. The 24-byte row takes longer than the 48-byte row.
A string shorter than one block of 32 bytes is handled by its tail. That is the likely
cause, and it was not measured separately. The 16-byte form is faster than the blocks at 4,
24 and 48 bytes, and it is not faster at 12, 200 or 4,000 bytes. The reader does not use it.

The reader checks every input for U+007F in one pass over all of its bytes, with no early
end. It searches for the position only when a U+007F is present, so that the admissible
start can end there. The table compares it with a search that stops at the first U+007F,
in both orders. All rows are portable and use no allocation:

| Input | Search, UTF-8 first | Search, U+007F first | Every byte, UTF-8 first (used by the reader) |
| --- | ---: | ---: | ---: |
| 64 bytes of ASCII | 39.08 ns [35.46, 40.01] | 39.62 ns [38.23, 41.05] | 16.68 ns [15.72, 17.19] |
| ASCII, 60,000 bytes | 24.15 µs [23.39, 24.74] | 23.67 µs [22.80, 24.39] | 2.70 µs [2.65, 2.82] |
| Mixed text | 70.27 µs [68.75, 71.47] | 72.50 µs [70.71, 73.86] | 59.41 µs [51.93, 67.17] |
| ASCII, last character not ASCII | 19.54 µs [18.61, 20.93] | 18.24 µs [17.87, 19.21] | 1.82 µs [1.79, 1.96] |

The search for the first U+007F does not overlap the range of the every-byte check on the
ASCII inputs. On mixed text the ranges of the two search orders overlap, and the every-byte
check's range lies below both of them. The UTF-8 check is a separate pass: safe code must validate
every byte to produce a `&str`, so no ASCII-only pass can replace it.

Native target (`-C target-cpu=native`, separate run at a higher load): the every-byte check
takes 2.84 µs [2.69, 3.17] on the 60,000-byte ASCII input. The 4,000-byte blocks row takes
356 ns [348, 376], against 163 ns in the portable run. The rows of the two runs are not
comparable, and this run shows no gain from `target-cpu=native`.

Capacity kept after one document, which `capacity_bytes` reports: reader 1,536 bytes for
the small document, 590,016 for 2,000 tables, 864 for repeated elements and 488 for long
strings; writer 1,416, 589,872, 712 and 336.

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
