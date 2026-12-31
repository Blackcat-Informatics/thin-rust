<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Delimited text in caller buffers

## Resources

Read CSV or TSV with caller storage and explicit limits. Size a whole field
before writing or stream its pieces to a fallible sink.

## Automatic

`Reader` borrows the input. Reading a field checks its grammar and UTF-8
and locates the following separator. A field with no doubled quote
decodes to a slice of the input, including a field with enclosing quotes.
The reader uses a 256-byte table to find the four control bytes of a
bare field. After 32 bytes without one it searches blocks of 32 bytes. Opening a stream initializes the table once. Its size and
the space for counts and positions are independent of the number of rows.

## Opt-in

Use `lines` for plain lines. No field grammar runs on this path.
Choose `next_with` or `write_with` to poll a stop request during a scan.
Set the four ceilings in `Limits` before opening an untrusted input.

With fragmented input, use `StreamReader` and reuse one buffer for
unfinished fields. A complete field and ending in one chunk need no copy.
The scanner resumes at the next byte of a split field. It validates
UTF-8 once the spelling and ending are known.

Use `FragmentReader` when a field can exceed the storage you want to give it.
It needs no joining buffer and no decoding buffer.

## Maximum throughput

Use `raw` for unchanged fields. When a changed field needs a fresh spelling,
`Writer::prepare` counts the embedded quotes and reports the complete
destination size. Reserve that many bytes and call `Prepared::write`.
For a growing buffer, reserve the same amount and use `Prepared::emit`
to append the pieces directly. Use `try_emit` when appending can fail.
Only a value with embedded quotes needs
another search for those quotes.

## Minimum memory

Budget one input slice, one output field and one reusable scratch slice.
`Field::scratch_len` gives the required scratch for a decoded field.
`FragmentReader` replaces the scratch for joining and decoding with four bytes
of its own state. Before the first field, both chunk readers track only
how much of the initial UTF-8 byte order mark has matched. On a mismatch
or an incomplete mark at EOF, they replay the prefix from a constant.
After a stripped mark the first field starts at byte three. Later marks
belong to the text.

The allocation tests measure the calling thread through replay, a refusal
and a plain line scan. A separate window covers opening and finishing a
fragment reader with four million bytes inside quotes, a bare null marker
and CRLF. The input arrives in chunks of one to seven bytes, including
each byte of the initial mark on its own.

## Trade-offs

Keeping the input borrowed requires it to outlive the fields. Byte ranges
let a caller keep positions separately. The writer sizes before writing
so that a rejected field leaves the destination intact. A doubled quote
requires both decoding and validation of the resulting text.

Run `make bench CRATE=thin-rust-delimited` to measure a full scan with
decoding. Each batch reads 4,096 copies of a record with a quoted delimiter
and a doubled quote, 32 times. The benchmark prints all 15 batch times,
their median and their range.

### Fields in pieces

`StreamReader` copies a split field into caller storage. `FragmentReader`
lends slices of the chunk and copies only a split character, an undecided
quote or a lone null marker. The comparison reads three inputs in chunks:

- short rows: 40,000 copies of `region,17,"a,b","a""b"` with CRLF, 960,000 bytes
- long quoted: four quoted fields of 1 MiB of `x`
- long bare: four bare fields of 1 MiB of `x`

The stream reader has room for the longest field and decodes each one. The
fragment visitor takes the length of each decoded text. The stream reader
needs 1,048,578 bytes to join the long quoted field. The fragment reader
needs no buffer.

With the initial mark tracked by a one-byte state, `StreamReader` and
`FragmentReader` occupy 440 and 464 bytes on `x86_64-pc-windows-msvc`,
and 352 and 364 bytes on `wasm32-unknown-unknown`. The previous sizes were
448 and 472 bytes on the native target and 356 and 368 bytes on WebAssembly.
These sizes come from `rustc 1.103.0-nightly` at `528ecff3e` with
`-Zprint-type-sizes`. The timings below predate this change.

| Input | Chunk | Copied by `StreamReader` | Copied by `FragmentReader` | Fragments |
| --- | ---: | ---: | ---: | ---: |
| Short rows | 64 | 10,000 | 0 | 205,000 |
| Short rows | 65,536 | 10 | 0 | 200,005 |
| Long quoted | 64 | 4,194,312 | 0 | 65,540 |
| Long quoted | 65,536 | 4,194,312 | 0 | 68 |
| Long bare | 65,536 | 4,194,304 | 0 | 68 |

Times are milliseconds for the whole input. Each value is the median of three
process medians, with the range of all batches. A process takes 15 batches in
rotating order after a warmup. The machine and compiler are those of the native
baseline below, pinned to logical CPU 6, with Node.js 27.0.0-alpha.0.5.0 for
WebAssembly. Other work was running, so overlapping ranges carry no conclusion.
`make bench CRATE=thin-rust-delimited` repeats the native comparison.

| Target and input | Chunk | `StreamReader` | `FragmentReader` |
| --- | ---: | ---: | ---: |
| Native short rows | 64 | 5.81 (3.95 to 7.77) | 7.52 (4.06 to 12.92) |
| Native short rows | 65,536 | 5.16 (3.78 to 9.63) | 5.85 (3.71 to 9.68) |
| Native long quoted | 64 | 2.25 (1.39 to 3.60) | 3.21 (1.94 to 7.05) |
| Native long quoted | 65,536 | 0.34 (0.28 to 0.62) | 0.24 (0.19 to 0.31) |
| Native long bare | 64 | 2.67 (1.55 to 6.42) | 3.60 (2.10 to 8.49) |
| Native long bare | 65,536 | 0.70 (0.55 to 3.03) | 0.57 (0.44 to 1.05) |
| WebAssembly short rows | 64 | 7.06 (4.86 to 29.86) | 8.00 (4.63 to 123.76) |
| WebAssembly short rows | 65,536 | 8.94 (6.12 to 42.92) | 9.40 (6.06 to 47.87) |
| WebAssembly long quoted | 64 | 4.18 (1.92 to 33.42) | 5.42 (2.69 to 30.68) |
| WebAssembly long quoted | 65,536 | 1.11 (0.72 to 4.95) | 1.03 (0.79 to 1.75) |
| WebAssembly long bare | 64 | 4.62 (2.50 to 20.57) | 6.54 (3.60 to 17.26) |
| WebAssembly long bare | 65,536 | 2.40 (1.71 to 7.05) | 2.23 (1.57 to 9.73) |

Fragments save storage. They save little time, and 64-byte chunks cost more
visits than the copy they avoid. Use `StreamReader` when a whole field fits.

### Control search

The table search reads one byte at a time. A separate experiment places one
control at the end of a slice and compares the table with 32-byte blocks. The
word search tests four needles in four eight-byte words. The lane search is a
safe byte loop for the compiler to vectorize. AVX2 uses intrinsics in the
experiment only. `find_byte` finds one needle, as in a quoted field. Values are
median nanoseconds per search over 15 batches, on an aligned slice.

| Target | Bytes | Table | Words | Lanes | AVX2 | `find_byte` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Native | 8 | 8.65 (5.11 to 8.87) | 10.03 (5.43 to 10.94) | 9.57 (4.53 to 9.79) | 9.75 (5.33 to 10.07) | 8.13 (5.19 to 8.69) |
| Native | 31 | 24.06 (18.56 to 55.44) | 25.66 (14.72 to 34.92) | 25.85 (14.76 to 29.39) | 23.92 (14.34 to 41.99) | 23.31 (13.09 to 28.85) |
| Native | 33 | 22.47 (16.50 to 35.02) | 6.33 (4.50 to 8.63) | 5.60 (4.08 to 27.59) | 5.72 (3.77 to 16.73) | 6.22 (3.71 to 9.39) |
| Native | 48 | 31.27 (18.34 to 32.84) | 16.24 (8.76 to 17.44) | 15.15 (8.13 to 16.91) | 15.22 (9.01 to 16.50) | 15.93 (12.49 to 18.84) |
| Native | 256 | 164.73 (114.08 to 197.26) | 35.52 (17.90 to 44.89) | 37.71 (18.54 to 44.57) | 17.37 (11.71 to 24.00) | 14.00 (7.75 to 17.77) |
| Native | 65,536 | 34986.80 (23773.87 to 50261.93) | 2485.49 (2283.05 to 3190.23) | 4323.97 (2908.10 to 4874.77) | 4286.59 (2917.79 to 5178.21) | 1794.38 (1413.39 to 2423.21) |
| WebAssembly | 8 | 7.90 (6.70 to 11.67) | 13.70 (9.76 to 28.55) | 13.61 (10.63 to 19.12) |  | 12.56 (8.27 to 18.33) |
| WebAssembly | 33 | 27.42 (16.94 to 36.30) | 20.47 (13.80 to 28.92) | 64.48 (45.87 to 85.69) |  | 18.43 (11.12 to 21.83) |
| WebAssembly | 256 | 178.07 (111.62 to 301.75) | 112.02 (81.36 to 138.11) | 408.87 (338.63 to 1267.86) |  | 51.04 (32.02 to 74.95) |
| WebAssembly | 65,536 | 33690.80 (26584.77 to 48179.21) | 16519.67 (15477.07 to 25792.16) | 95275.98 (81940.98 to 150252.69) |  | 6901.75 (6135.56 to 14442.84) |
| WebAssembly with `simd128` | 256 | 178.07 (105.36 to 220.79) | 87.02 (63.63 to 119.49) | 47.77 (33.08 to 62.13) |  | 28.56 (24.21 to 51.64) |
| WebAssembly with `simd128` | 65,536 | 29011.92 (21882.46 to 43934.25) | 12497.33 (10381.49 to 14817.59) | 3188.43 (2557.95 to 4416.10) |  | 3871.03 (2528.13 to 5348.54) |

The crossover is at 33 bytes, one byte past a whole block. A tail shorter than
a block goes byte by byte, which shows at 31 and 48 bytes. Slices that start
one or seven bytes later give similar times. The lane search loses to the
table on WebAssembly without `simd128`. AVX2 takes about half the time of safe words
at 256 bytes and more time at 65,536. The crate keeps the safe search.

The reader therefore checks 32 bytes with the table and then calls
`thin-rust-byte-search`. A quoted field uses `find_byte`. A bare field uses
`find_byte2_or_below`, which also stops at other bytes up to CR, such as a tab.
The reader checks each candidate with the table and starts over with 32 single
bytes, so text with many tabs gains little. The check of the first 32 bytes is
inline and the block search is a separate function. A search behind one call
makes short rows 6 to 20 percent slower at the median.

Two builds of `Reader` alternate over the inputs above. Values are
milliseconds as in the previous table.

| Target and input | Table only | Table, then blocks |
| --- | ---: | ---: |
| Native short rows | 4.29 (2.14 to 5.92) | 4.10 (1.92 to 6.74) |
| Native long quoted | 2.46 (1.56 to 2.73) | 0.23 (0.19 to 0.30) |
| Native long bare | 2.22 (1.56 to 2.90) | 0.57 (0.44 to 1.55) |
| WebAssembly short rows | 8.01 (5.02 to 30.64) | 8.22 (4.83 to 37.11) |
| WebAssembly long quoted | 2.57 (1.71 to 7.62) | 0.95 (0.68 to 2.73) |
| WebAssembly long bare | 3.85 (2.13 to 19.47) | 2.11 (1.42 to 6.02) |

Long quoted fields gain most, and long bare fields gain on both targets.
Short rows show no difference above the noise. A second run alternates the
previous readers and these in one native binary on short fields, with chunks of
4,096 bytes. Neither `Reader` nor `StreamReader` is slower at the median.

### Native baseline

The release benchmark for version 0.1.0 uses one thread, 32 warmup reads
and 3,145,728 input bytes per batch. On an AMD Ryzen AI Max+ 395 with
94 GiB of RAM under Linux 7.3.8, the median is 20,892,158 ns per batch,
about 144 MiB/s. The range is 13,146,768 to 94,659,769 ns. Other tasks
share the machine. The compiler is `rustc 1.103.0-nightly` at `47a8f579a`
with Cargo `1.103.0-nightly` at `27b02cce6`, the default
`x86_64-unknown-linux-gnu` features and the release profile.

Batch times in nanoseconds, in run order.

```text
21575277 20813320 13272114 13459419 17185178
20892158 13146768 19912597 61223935 80034806
15233306 75444192 47930102 28619227 94659769
```

### Direct comparison with the field grammar of Isotrip

The donor is `token` and `append` in `isotrip-columnar` at
`79a7dffcd3e100f328057aa15587f5b85f3fd714`. Compare these with
`Reader::next_field`, `Field::decode`, `Writer::prepare` and
`Prepared::emit` in version 0.1.0. The caller on each side charges
a checked counter, owns the decoded strings and writes to a growing
byte vector. Both sides read the same nullable text and produce equal
bytes and rows. Neither side parses decimal or timestamp values.

The compiler, machine and target are as above. The comparison builds
the two libraries and one caller directly with `rustc --edition=2024 -O`.
The workspace lockfile has SHA-256
`e10e61c96423a005fc33c0c4634ee614b456c736b1cd79693ef6e9a1531e1e9f`.
The caller uses one thread pinned to logical CPU 9 with a 4 GiB memory
limit and no swap. Each of six rounds warms both paths and measures
41 pairs in alternating order. Each batch reads or writes the entire
input 16 times. The table gives median batch times in milliseconds
and the median and middle half of the 246 paired time ratios.

| Work | Donor | This crate | Crate time / donor time |
| --- | ---: | ---: | ---: |
| Read short fields | 27.994 | 26.988 | 0.978 (0.913–1.054) |
| Write short fields | 7.726 | 5.410 | 0.697 (0.634–0.729) |
| Read long fields | 5.999 | 5.347 | 0.885 (0.841–0.929) |
| Write long fields | 9.028 | 5.828 | 0.634 (0.565–0.696) |

Both files use commas, double quotes, LF, an empty bare null and a
retained initial mark. The short file has 4,096 rows and 144,383 bytes.
Its first field cycles over a marked letter, a comma, a quote and a
line break in text. Its second cycles over null, empty text and a tilde.
The remaining fields are `-3.92` and `1970-01-01T00:00:01Z`.
The long file has 512 rows and 342,418 bytes. Each row has 360 bytes
of plain text followed by the row number, a comma, a space and 300
copies of `x` in a quoted field. The middle half for short reads spans
parity. These measurements support no consistent speedup for that case.
