<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-deflate`

The cost of decoding follows the length of the output. The cost of encoding
follows the level and how the input repeats. See the [README](README.md) for
the items.

## Automatic

- The decoder reads eight bytes of input at once. After the first kilobyte of
  a block, two short literals that follow each other come from one entry of
  the table.
- A code table is no wider than its longest code. It grows by doubling, so a
  short block costs little. The tables of the fixed code are built once for
  a decoder.
- A match is copied in whole arrays of 32 bytes. One from fewer than 32 bytes
  back first widens its pattern.
- The encoder compares 16 bytes at a time to measure a match.
- Data that does not compress is stored, and a stored block is copied in one
  step in both directions.
- Decoded bytes go to the vector of the caller with one copy from the window,
  and the encoder writes to that vector without a buffer between them.
- With the `std` feature, `thin-rust-crc32` finds the checksum of a gzip
  member with the best instructions of the processor.

## Opt-in

- Keep one `GzipDecoder` or `Inflater` and one output buffer for many inputs,
  and call `reset` before each. A warm decoder allocates nothing. The code tables of a short input take most
  of its time, so join small records into one stream.
- Reserve the output when you know its length, as `inflate::decompress_into`
  allows.
- Choose level 1 for speed. Choose level 9 only for data that is written once
  and read often.
- Use raw DEFLATE where another layer already checks the data. It saves the
  checksum.
- Call `sync_flush` only where a reader waits for the bytes. Each call ends a
  block and adds an empty one.
- Without the `std` feature, state the processor features that
  `thin-rust-crc32` needs in the build target.

## Maximum throughput

These are medians in microseconds for one call, with the least and the
greatest of 25 batches in brackets. The build is release for the default
`x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`. The columns give
the length of the plain data. An encoder is made for each call. The two
decoders and the output buffer are kept.

`words` are words of a small vocabulary in random order. `lines` differ in a
counter. `noise` is random bytes.

| Operation | Input | 512 bytes | 4 KiB | 1 MiB | MB/s at 1 MiB |
| --- | --- | --- | --- | --- | --- |
| `Deflater`, level 0 | words | 4.36 (4.13 to 8.08) | 15.0 (11.4 to 48.4) | 3,385 (2,250 to 4,801) | 310 |
| `Deflater`, level 0 | lines | 4.00 (3.35 to 9.62) | 16.2 (13.4 to 20.5) | 3,635 (2,854 to 3,854) | 288 |
| `Deflater`, level 0 | noise | 10.5 (8.32 to 12.4) | 22.2 (19.9 to 42.7) | 3,775 (3,048 to 4,409) | 278 |
| `Deflater`, level 1 | words | 14.2 (10.5 to 24.3) | 58.9 (49.2 to 125) | 7,875 (5,925 to 12,020) | 133 |
| `Deflater`, level 1 | lines | 37.7 (24.9 to 91.3) | 37.5 (27.9 to 47.3) | 2,184 (1,869 to 2,351) | 480 |
| `Deflater`, level 1 | noise | 41.5 (36.8 to 73.7) | 99.5 (70.5 to 199) | 34,222 (29,349 to 44,788) | 31 |
| `Deflater`, level 6 | words | 12.8 (12.4 to 13.9) | 101 (68.2 to 460) | 58,256 (52,703 to 68,372) | 18 |
| `Deflater`, level 6 | lines | 36.7 (31.9 to 49.8) | 44.9 (42.4 to 117) | 4,755 (3,474 to 5,087) | 221 |
| `Deflater`, level 6 | noise | 41.5 (34.4 to 79.2) | 87.7 (73.2 to 215) | 34,565 (28,380 to 39,970) | 30 |
| `Deflater`, level 9 | words | 12.7 (12.4 to 17.9) | 112 (75.1 to 686) | 244,390 (191,056 to 344,384) | 4 |
| `Deflater`, level 9 | lines | 27.8 (24.6 to 54.5) | 72.9 (69.0 to 76.5) | 26,541 (24,358 to 30,397) | 40 |
| `Deflater`, level 9 | noise | 36.4 (34.9 to 40.4) | 93.6 (82.8 to 177) | 36,323 (29,829 to 39,275) | 29 |
| `Inflater` | words | 2.75 (2.39 to 5.02) | 9.80 (6.77 to 14.0) | 1,105 (1,063 to 1,491) | 949 |
| `Inflater` | lines | 2.78 (2.46 to 5.93) | 8.59 (6.87 to 49.0) | 703 (495 to 833) | 1,492 |
| `Inflater` | noise | 0.053 (0.048 to 0.11) | 0.12 (0.10 to 0.17) | 50.4 (44.3 to 68.5) | 20,795 |
| `GzipDecoder` | words | 3.17 (2.39 to 3.53) | 10.5 (8.12 to 70.3) | 1,124 (1,046 to 1,193) | 932 |
| `GzipDecoder` | lines | 2.88 (2.82 to 3.38) | 8.55 (7.15 to 16.4) | 747 (496 to 837) | 1,405 |
| `GzipDecoder` | noise | 0.17 (0.16 to 0.18) | 0.33 (0.25 to 0.40) | 80.4 (68.0 to 98.9) | 13,049 |
| `gzip::decompress` | words | 4.95 (4.58 to 7.17) | 10.6 (9.63 to 14.9) | 941 (891 to 1,228) | 1,115 |
| `gzip::decompress` | lines | 4.16 (2.81 to 5.38) | 10.3 (8.64 to 16.0) | 693 (628 to 1,100) | 1,512 |
| `gzip::decompress` | noise | 1.41 (1.30 to 1.54) | 1.63 (1.48 to 2.84) | 85.0 (75.9 to 102) | 12,333 |

These are the lengths in bytes of the gzip form of 1 MiB.

| Input | Level 1 | Level 6 | Level 9 |
| --- | --- | --- | --- |
| words | 214,062 | 150,109 | 141,091 |
| lines | 89,247 | 86,999 | 86,235 |
| noise | 1,048,754 | 1,048,754 | 1,048,754 |

`common_prefix_len` of equal slices takes
5.4 ns for 7, 2.6 ns for 15, 2.2 ns for 30 and 14.1 ns for 258 bytes.

### Comparison with the donor

The donor is PurRDF's `purrdf-deflate` at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`. It copies matches, compares prefixes
and hashes positions with vector and pointer kernels. This crate has no unsafe
code: compared with those kernels, it takes less time or the same on x86-64.

Both ran in turn in one process on the same input over 61 pairs of batches, and
both gave the same bytes. Each cell is the median of the ratio of a pair, this
crate to the donor, with its quartiles in brackets. A value below 1 means that
this crate takes less time. `text` is words, `binary` is records with counters
and floats, `noise` is random bytes and `repeat` is one phrase of 19 bytes again
and again. `native` is the build for the processor of the machine.

| Operation | Input | `x86-64`, 4 KiB | `x86-64`, 1 MiB | `native`, 4 KiB | `native`, 1 MiB |
| --- | --- | --- | --- | --- | --- |
| Encode, level 1 | text | 0.88 (0.84 to 0.91) | 0.89 (0.85 to 0.94) | 0.85 (0.82 to 0.89) | 0.88 (0.85 to 0.90) |
| Encode, level 1 | binary | 0.81 (0.77 to 0.86) | 0.91 (0.84 to 0.96) | 0.81 (0.78 to 0.83) | 0.90 (0.85 to 0.95) |
| Encode, level 1 | noise | 0.87 (0.78 to 0.93) | 0.91 (0.86 to 0.95) | 0.80 (0.79 to 0.81) | 0.92 (0.86 to 0.98) |
| Encode, level 1 | repeat | 0.92 (0.86 to 0.96) | 0.80 (0.78 to 0.85) | 0.93 (0.91 to 0.95) | 0.98 (0.98 to 1.01) |
| Encode, level 6 | text | 0.90 (0.87 to 0.95) | 0.93 (0.92 to 0.95) | 0.90 (0.81 to 0.94) | 0.95 (0.92 to 0.98) |
| Encode, level 6 | binary | 0.81 (0.74 to 0.91) | 0.95 (0.88 to 1.04) | 0.83 (0.81 to 0.89) | 0.97 (0.93 to 1.01) |
| Encode, level 6 | noise | 0.85 (0.78 to 0.94) | 0.90 (0.87 to 0.93) | 0.79 (0.79 to 0.80) | 0.91 (0.88 to 0.98) |
| Encode, level 6 | repeat | 0.73 (0.70 to 0.78) | 0.66 (0.61 to 0.67) | 0.71 (0.70 to 0.73) | 0.61 (0.60 to 0.62) |
| Encode, level 9 | text | 0.88 (0.84 to 0.90) | 0.94 (0.92 to 0.97) | 0.92 (0.87 to 0.95) | 0.96 (0.95 to 0.99) |
| Encode, level 9 | binary | 0.81 (0.78 to 0.87) | 0.96 (0.94 to 0.99) | 0.82 (0.78 to 0.84) | 0.97 (0.94 to 0.99) |
| Encode, level 9 | noise | 0.85 (0.78 to 0.93) | 0.91 (0.88 to 0.94) | 0.79 (0.79 to 0.80) | 0.92 (0.88 to 0.95) |
| Encode, level 9 | repeat | 0.76 (0.73 to 0.78) | 0.68 (0.63 to 0.70) | 0.73 (0.70 to 0.75) | 0.61 (0.59 to 0.62) |
| Decode | text | 0.68 (0.65 to 0.71) | 0.79 (0.76 to 0.83) | 0.69 (0.62 to 0.71) | 0.90 (0.85 to 0.94) |
| Decode | binary | 0.79 (0.76 to 0.84) | 0.85 (0.83 to 0.87) | 0.82 (0.78 to 0.86) | 0.88 (0.85 to 0.91) |
| Decode | noise | 1.02 (0.97 to 1.07) | 0.99 (0.96 to 1.02) | 0.98 (0.96 to 0.99) | 0.99 (0.96 to 1.01) |
| Decode | repeat | 0.53 (0.49 to 0.58) | 0.71 (0.68 to 0.74) | 0.60 (0.58 to 0.61) | 0.63 (0.58 to 0.66) |

The ratios are 0.53 to 1.02 in the `x86-64` build and 0.60 to 0.99 in
the `native` build.

For 1 MiB that repeats a random phrase, these are the ratios of the time to
decode it, by the length of the phrase. `log` is lines of a log, and `sparse` is
runs of zeros between random bytes.

| Phrase | `x86-64` | `native` |
| --- | --- | --- |
| 1 byte | 0.45 (0.45 to 0.46) | 0.48 (0.48 to 0.48) |
| 2 bytes | 0.57 (0.56 to 0.58) | 0.61 (0.60 to 0.62) |
| 3 bytes | 0.51 (0.49 to 0.53) | 0.73 (0.65 to 0.74) |
| 4 bytes | 0.60 (0.59 to 0.63) | 0.70 (0.66 to 0.71) |
| 7 bytes | 0.66 (0.63 to 0.71) | 0.78 (0.76 to 0.79) |
| 8 bytes | 0.50 (0.49 to 0.52) | 0.67 (0.64 to 0.68) |
| 12 bytes | 0.48 (0.46 to 0.49) | 0.74 (0.65 to 0.75) |
| 15 bytes | 0.66 (0.57 to 0.71) | 0.65 (0.60 to 0.70) |
| 16 bytes | 0.55 (0.51 to 0.58) | 0.60 (0.54 to 0.61) |
| 18 bytes | 0.76 (0.73 to 0.79) | 0.72 (0.64 to 0.74) |
| 20 bytes | 0.76 (0.74 to 0.79) | 0.61 (0.60 to 0.67) |
| 24 bytes | 0.48 (0.46 to 0.49) | 0.70 (0.62 to 0.72) |
| 31 bytes | 0.70 (0.68 to 0.71) | 0.53 (0.53 to 0.54) |
| 32 bytes | 0.64 (0.61 to 0.67) | 0.70 (0.64 to 0.72) |
| 33 bytes | 0.73 (0.69 to 0.76) | 0.73 (0.71 to 0.79) |
| 48 bytes | 0.40 (0.39 to 0.41) | 0.76 (0.72 to 0.77) |
| 64 bytes | 0.58 (0.56 to 0.63) | 0.63 (0.62 to 0.64) |
| 100 bytes | 0.59 (0.56 to 0.62) | 0.59 (0.57 to 0.63) |
| 300 bytes | 0.61 (0.56 to 0.64) | 0.63 (0.62 to 0.64) |
| 5000 bytes | 0.61 (0.56 to 0.63) | 0.63 (0.56 to 0.65) |
| log | 0.63 (0.59 to 0.67) | 0.66 (0.61 to 0.68) |
| sparse | 0.56 (0.54 to 0.60) | 0.57 (0.56 to 0.60) |

The donor also has kernels for NEON and for the `simd128` instructions of
WebAssembly. They were not moved. No measurement on 64-bit Arm or of the donor
with `simd128` was made for that choice.

### Blocks without output

These are medians in milliseconds, with the least and the greatest of the runs
in brackets, for 1 MiB of blocks that decode to nothing. `short codes` are
dynamic blocks whose codes have one bit, the form that zlib accepts. `long
codes` are blocks whose end has a code of 11 bits and whose distance has one of
8, which fill the tables of this crate. zlib refuses such an incomplete code.

| Blocks | This crate | Donor | zlib |
| --- | --- | --- | --- |
| short codes | 72 (63 to 92) | 606 | 134 (123 to 147) |
| short codes, in turn with fixed blocks | 62 (48 to 71) | 1252 | 123 (115 to 135) |
| long codes | 108 (103 to 121) | 725 | refused |
| long codes, in turn with fixed blocks | 98 (94 to 108) | 1756 | refused |
| fixed blocks | 12 (9 to 14) | 11 | 24 (21 to 28) |

zlib is version 1.3.1, called from Python.

### WebAssembly

These are medians in microseconds under Node.js 27, with the least and the
greatest of 25 batches in brackets. A caller outside the repository timed the
calls from JavaScript, startup excluded. The inputs are of the same kinds. The
code is the same in both builds. The second one is built with
`-C target-feature=+simd128`, and its batches ran in turn with those of the
first. The last column is the median ratio of a pair, second to first.

| Operation | Input | Length | Portable build | With `simd128` | Ratio |
| --- | --- | --- | --- | --- | --- |
| `Deflater`, level 1 | words | 4 KiB | 21.5 (18.8 to 37.6) | 20.9 (18.5 to 33.1) | 0.99 |
| `Deflater`, level 1 | words | 1 MiB | 8,251 (6,504 to 10,754) | 7,528 (5,706 to 12,623) | 0.89 |
| `Deflater`, level 1 | lines | 4 KiB | 10.3 (9.70 to 18.6) | 10.5 (9.78 to 17.7) | 1.02 |
| `Deflater`, level 1 | lines | 1 MiB | 2,799 (2,191 to 3,727) | 2,002 (1,518 to 2,789) | 0.70 |
| `Deflater`, level 1 | noise | 4 KiB | 54.3 (39.9 to 68.3) | 52.3 (40.3 to 64.8) | 1.01 |
| `Deflater`, level 1 | noise | 1 MiB | 39,312 (30,173 to 48,650) | 38,036 (28,758 to 47,722) | 0.97 |
| `Deflater`, level 6 | words | 4 KiB | 51.8 (48.6 to 82.2) | 54.3 (49.6 to 102) | 1.03 |
| `Deflater`, level 6 | words | 1 MiB | 49,466 (45,552 to 61,913) | 50,458 (45,393 to 63,523) | 0.99 |
| `Deflater`, level 6 | lines | 4 KiB | 14.8 (14.7 to 19.5) | 15.2 (15.0 to 18.7) | 1.02 |
| `Deflater`, level 6 | lines | 1 MiB | 6,377 (4,291 to 7,495) | 5,052 (3,596 to 6,317) | 0.85 |
| `Deflater`, level 6 | noise | 4 KiB | 40.5 (34.2 to 62.7) | 42.4 (34.0 to 58.3) | 1.00 |
| `Deflater`, level 6 | noise | 1 MiB | 40,654 (31,361 to 78,238) | 39,410 (29,104 to 62,306) | 0.97 |
| `Deflater`, level 9 | words | 4 KiB | 57.7 (55.8 to 91.3) | 59.0 (56.9 to 95.5) | 1.02 |
| `Deflater`, level 9 | words | 1 MiB | 201,418 (157,661 to 265,633) | 200,792 (163,232 to 318,208) | 1.01 |
| `Deflater`, level 9 | lines | 4 KiB | 33.7 (33.0 to 49.9) | 35.6 (35.0 to 51.7) | 1.06 |
| `Deflater`, level 9 | lines | 1 MiB | 29,888 (22,362 to 36,036) | 30,902 (25,047 to 42,436) | 1.08 |
| `Deflater`, level 9 | noise | 4 KiB | 37.6 (34.0 to 63.2) | 37.7 (34.3 to 59.5) | 1.02 |
| `Deflater`, level 9 | noise | 1 MiB | 30,148 (29,389 to 42,687) | 29,279 (28,664 to 42,055) | 0.97 |
| `Inflater` | words | 4 KiB | 8.30 (7.99 to 20.4) | 8.25 (7.85 to 14.4) | 0.98 |
| `Inflater` | words | 1 MiB | 1,149 (970 to 1,400) | 1,190 (942 to 1,385) | 0.97 |
| `Inflater` | lines | 4 KiB | 6.63 (6.58 to 10.8) | 6.54 (6.43 to 8.59) | 0.98 |
| `Inflater` | lines | 1 MiB | 1,015 (669 to 1,218) | 970 (651 to 1,164) | 0.96 |
| `Inflater` | noise | 4 KiB | 0.11 (0.091 to 0.14) | 0.11 (0.091 to 0.14) | 0.97 |
| `Inflater` | noise | 1 MiB | 53.5 (51.5 to 70.5) | 52.8 (51.5 to 57.1) | 0.99 |

### 64-bit Arm

No measurement on 64-bit Arm is recorded, so nothing is claimed for it. The CI
job `NEON kernels` runs the tests and the benchmark there.

| Operation | Input | 512 bytes | 4 KiB | 1 MiB |
| --- | --- | --- | --- | --- |
| `Deflater`, level 6 | words | not measured | not measured | not measured |
| `Deflater`, level 6 | lines | not measured | not measured | not measured |
| `Inflater` | words | not measured | not measured | not measured |
| `Inflater` | lines | not measured | not measured | not measured |

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the
machine busy during the runs, which widens the spread. Compare the rows of
one table with each other, not one table with the next. Repeat the first
table with the command below.

```sh
make bench CRATE=thin-rust-deflate
```

The benchmark warms up for 20 ms, takes from that the number of calls that
fill 4 ms, and then times 25 batches of them.

## Minimum memory

- A decoder holds a window of 128 KiB and its code tables, at most
  `Inflater::max_live_heap_bytes` together.
- An encoder holds at most 480 KiB, whatever the length of the input. Its
  buffers have their full size after the first megabyte.
- A result under a limit gets no room for more bytes than the limit admits.
  While it grows, the old and the new buffer exist together.
- To decode without a whole output in memory, pass a small buffer to the
  `feed` operation of a decoder again and again.
- `tests/allocations.rs` holds each of these bounds.

## Trade-offs

- A higher level takes more time for fewer bytes. The two tables above show
  the exchange.
- `gzip::decompress` allocates its decoder and its output on each call. A kept
  decoder avoids both.
- The window of the decoder is four times the 32 KiB that the format needs. It
  moves less often in return.
- The encoder gives the same bytes on every processor. It does not choose
  another search for a faster one.
- A dynamic block of less than a kilobyte of output decodes one literal at a
  time. Entries for pairs would cost more to build than they save.
