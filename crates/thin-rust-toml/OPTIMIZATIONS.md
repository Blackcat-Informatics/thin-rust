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
  of 32 bytes. One pass over the whole input checks UTF-8, and a second one finds
  U+007F, which no part of TOML admits.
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

Measured by the `thin-rust-toml-baseline` benchmark (`cargo bench -p thin-rust-toml`) at
revision `caaeb9a`, with rustc 1.103.0-nightly (47a8f579a, 2026-12-20), on an AMD Ryzen AI
Max+ 395 with 32 logical CPUs. The host load average was 52 to 66 during the run, so the
ranges are wide and neighbouring rows overlap. Each time is the median per operation; the
bracket gives the low and high estimates of the harness. The allocation columns come from
one counted call: allocations, resizes and bytes requested, with the peak of the working
storage. The run does not compare with the code before the storage change, and its
`change` figures against the saved baseline are not used.

Documents, one call per row:

| Document and form | Fresh storage | Prepared storage |
| --- | --- | --- |
| Small service file, read | 2.76 µs [2.63, 2.99]; 8 alloc, 6 resize, 1,672 B peak | 2.80 µs [2.69, 2.97]; 2 alloc, 200 B peak |
| Small, write, same output | 3.01 µs [2.71, 3.32]; 8 alloc, 6 resize, 1,544 B peak | 2.71 µs [2.52, 3.18]; 1 alloc, 192 B peak |
| Small, rewrite (fresh: new output; prepared: same output) | 7.43 µs [6.76, 7.89]; 17 alloc, 3,504 B peak | 6.12 µs [5.96, 6.46]; 3 alloc, 392 B peak |
| 2,000 tables, read | 1.80 ms [1.76, 1.83]; 4 alloc, 34 resize, 590,016 B peak | 1.45 ms [1.42, 1.58]; 0 alloc |
| 2,000 tables, write, same output | 1.41 ms [1.25, 1.48]; 5 alloc, 35 resize | 1.44 ms [1.35, 1.62]; 0 alloc |
| 2,000 tables, rewrite (fresh: new output; prepared: same output) | 2.99 ms [2.69, 3.15]; 10 alloc, 83 resize | 2.70 ms [2.51, 2.96]; 0 alloc |
| 2,000 repeated elements, read | 2.00 ms [1.93, 2.09]; 6 alloc, 3 resize, 992 B peak | 2.31 ms [2.13, 2.54]; 1 alloc, 192 B peak |
| 2,000 repeated elements, write, same output | 2.22 ms [2.07, 2.47]; 7 alloc, 840 B peak | 2.40 ms [2.18, 2.50]; 1 alloc, 192 B peak |
| 2,000 repeated elements, rewrite (fresh: new output; prepared: same output) | 4.46 ms [3.96, 4.96]; 14 alloc, 132,904 B peak | 4.77 ms [4.46, 4.96]; 2 alloc, 384 B peak |
| 50 long strings of 3.8 KB, read | 109 µs [102, 117]; 5 alloc, 616 B peak | 97 µs [89, 102]; 1 alloc, 192 B peak |
| 50 long strings, write, same output | 96 µs [86, 108]; 6 alloc, 464 B peak | 115 µs [100, 119]; 1 alloc, 192 B peak |
| 50 long strings, rewrite (fresh: new output; prepared: same output) | 244 µs [225, 255]; 12 alloc, 245,432 B peak | 263 µs [211, 285]; 2 alloc, 384 B peak |
| 25 long strings with an escape, read | 99 µs [94, 106]; 30 alloc, 50 resize, 15,816 B peak | 106 µs [100, 114]; 26 alloc, 15,392 B peak |

Scanning one string value, with no allocation in any row:

| Length | 32-byte blocks | Byte by byte | 16 bytes one by one, then blocks |
| --- | ---: | ---: | ---: |
| 4 bytes | 9.57 ns [8.36, 10.84] | 6.07 ns [5.69, 6.45] | 10.13 ns [9.45, 10.43] |
| 12 bytes | 18.12 ns [16.18, 19.38] | 11.11 ns [10.83, 11.33] | 16.37 ns [13.46, 18.44] |
| 24 bytes | 31.71 ns [28.57, 33.57] | 17.32 ns [15.09, 18.22] | 26.89 ns [25.39, 31.62] |
| 48 bytes | 21.91 ns [19.72, 25.56] | 37.35 ns [36.45, 38.25] | 28.16 ns [24.53, 29.65] |
| 200 bytes | 25.93 ns [24.67, 26.57] | 173.3 ns [167.8, 186.4] | 59.98 ns [57.64, 64.30] |
| 4,000 bytes | 354.7 ns [347.3, 368.5] | 2,190 ns [2,085, 2,412] | 327.4 ns [311.6, 348.6] |

The 24- and 48-byte rows do not rise in step with length, which shows the noise of this run.

Whole-input passes over the 60,000-byte ASCII input, or over the mixed input, 0 allocations:

| Input and pass order | Time [range] |
| --- | ---: |
| ASCII: UTF-8 pass, then U+007F pass | 25.97 µs [24.95, 27.56] |
| ASCII: U+007F pass, then UTF-8 pass | 25.69 µs [24.13, 26.58] |
| Mixed text: UTF-8 pass, then U+007F pass | 67.63 µs [65.41, 70.19] |
| Mixed text: U+007F pass, then UTF-8 pass | 73.61 µs [71.61, 92.09] |

The two orders of each input overlap within their ranges, so the order is not measured to
matter. This run has no single-pass variant, so no figure for a combined U+007F check is
claimed. Safe code must validate every byte to produce a `&str`, so the UTF-8 pass cannot
be replaced by an ASCII-only pass.

The reader keeps the 32-byte blocks with separate UTF-8 and U+007F passes. In this run the
blocks are about 6 times faster than a byte loop for strings of 200 and 4,000 bytes and
about 1.8 times faster for 48 bytes. For strings of 4 to 24 bytes the byte loop is 1.6 to
1.8 times faster; see Trade-offs.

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

- The storage of an earlier element of an array of tables is reused by the next element,
  but the vectors keep their capacity until the reader, the writer or their scratch is
  dropped.
- An error costs one more pass over the input before it, to count lines and characters.
- A reader takes the input as one slice and accepts no further pieces. Hold the whole
  document in memory before you start.
- The bound on the work holds for every input. A hash table could be faster on large
  tables of short names and would need protection from chosen names.
- The 32-byte blocks are slower than a byte loop for strings of 4 to 24 bytes in the
  measurement above. The reader uses the blocks for every length; a choice by length is
  not implemented.
- The prepared read of repeated elements is slower than the fresh read in that
  measurement (2.31 ms against 2.00 ms, with ranges that do not overlap). The run does not
  explain it, so the prepared form is not recommended for that document shape.
- The crate has no unsafe code and no vector kernels of its own.
