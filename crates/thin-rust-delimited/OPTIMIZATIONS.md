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
of its own state.
The allocation test measures the calling thread from opening the reader
and writer through replay, a refusal and a plain line scan.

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
fragment visitor takes the length of each decoded text. On native Rust the
stream reader occupies 448 bytes and needs 1,048,578 bytes to join the long
quoted field. The fragment reader occupies 472 bytes and needs no buffer. On
WebAssembly the two readers occupy 356 and 368 bytes.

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
| Native short rows | 64 | 5.11 (2.98 to 6.66) | 5.33 (3.16 to 7.59) |
| Native short rows | 65,536 | 4.85 (3.04 to 6.97) | 4.81 (2.97 to 8.21) |
| Native long quoted | 64 | 1.51 (1.04 to 2.77) | 2.45 (1.61 to 3.98) |
| Native long quoted | 65,536 | 0.28 (0.22 to 0.48) | 0.20 (0.15 to 0.38) |
| Native long bare | 64 | 2.16 (1.50 to 3.01) | 3.21 (1.77 to 4.45) |
| Native long bare | 65,536 | 0.61 (0.30 to 0.77) | 0.50 (0.25 to 0.56) |
| WebAssembly short rows | 64 | 7.21 (4.49 to 11.38) | 8.46 (4.56 to 13.15) |
| WebAssembly short rows | 65,536 | 6.02 (4.67 to 12.54) | 5.90 (4.83 to 12.28) |
| WebAssembly long quoted | 64 | 2.56 (2.12 to 5.69) | 3.27 (2.54 to 11.07) |
| WebAssembly long quoted | 65,536 | 0.90 (0.61 to 1.82) | 0.81 (0.52 to 2.28) |
| WebAssembly long bare | 64 | 3.52 (2.45 to 7.33) | 3.86 (3.01 to 7.12) |
| WebAssembly long bare | 65,536 | 2.21 (1.26 to 5.30) | 1.91 (1.19 to 2.92) |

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
| Native | 8 | 8.65 | 10.03 | 9.57 | 9.75 | 8.13 |
| Native | 31 | 24.06 | 25.66 | 25.85 | 23.92 | 23.31 |
| Native | 33 | 22.47 | 6.33 | 5.60 | 5.72 | 6.22 |
| Native | 48 | 31.27 | 16.24 | 15.15 | 15.22 | 15.93 |
| Native | 256 | 164.73 | 35.52 | 37.71 | 17.37 | 14.00 |
| Native | 65,536 | 34,987 | 2,485 | 4,324 | 4,287 | 1,794 |
| WebAssembly | 8 | 7.90 | 13.70 | 13.61 | | 12.56 |
| WebAssembly | 33 | 27.42 | 20.47 | 64.48 | | 18.43 |
| WebAssembly | 256 | 178.07 | 112.02 | 408.87 | | 51.04 |
| WebAssembly | 65,536 | 33,691 | 16,520 | 95,276 | | 6,902 |
| WebAssembly with `simd128` | 256 | 178.07 | 87.02 | 47.77 | | 28.56 |
| WebAssembly with `simd128` | 65,536 | 29,012 | 12,497 | 3,188 | | 3,871 |

The crossover is at 33 bytes, one byte past a whole block. A tail shorter than
a block goes byte by byte, which shows at 31 and 48 bytes. Slices that start
one or seven bytes later give similar times. The lane search loses to the
table on WebAssembly without `simd128`. AVX2 takes about half the time of safe words
at 256 bytes and more time at 65,536. The crate keeps the safe search.

The reader therefore checks 32 bytes with the table and then calls
`thin-rust-byte-search`. A quoted field uses `find_byte`. A bare field uses
`find_byte2_or_below`, which also stops at other bytes up to CR, such as a tab.
The reader checks each candidate with the table and starts over with 32 single
bytes, so text with many tabs gains little. Two builds of `Reader` alternate
over the inputs above. Values are milliseconds as in the previous table.

| Target and input | Table only | Table, then blocks |
| --- | ---: | ---: |
| Native short rows | 2.51 (2.02 to 4.59) | 3.05 (1.85 to 5.28) |
| Native long quoted | 1.85 (1.52 to 2.75) | 0.19 (0.15 to 0.33) |
| Native long bare | 2.19 (0.97 to 3.03) | 0.49 (0.24 to 0.57) |
| WebAssembly short rows | 6.20 (3.84 to 15.35) | 5.98 (4.46 to 15.21) |
| WebAssembly long quoted | 2.13 (1.36 to 4.47) | 0.80 (0.51 to 2.23) |
| WebAssembly long bare | 2.16 (1.47 to 4.40) | 1.94 (1.23 to 2.76) |

Long quoted fields gain most. Short rows show no difference above the noise,
and neither do long bare fields on WebAssembly.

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
