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
- The encoder compares 16 bytes at a time to measure a match. Its chains hold
  positions in the stream, so a move of its window changes no entry.
- Data that does not compress is stored, and a stored block is copied in one
  step in both directions.
- Decoded bytes go to the vector of the caller with one copy from the window,
  and the encoder writes to that vector without a buffer between them.
- With the `std` feature, `thin-rust-crc32` finds the checksum of a gzip
  member with the best instructions of the processor.

## Opt-in

- Keep one `GzipDecoder` or `Inflater` and one output buffer for many inputs,
  and call `reset` before each. A warm decoder allocates nothing. The code
  tables of a short input take most of its time, so join small records into
  one stream.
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
| `Deflater`, level 0 | words | 3.78 (2.96 to 3.97) | 14.8 (10.5 to 16.6) | 3,473 (2,786 to 3,812) | 302 |
| `Deflater`, level 0 | lines | 3.87 (3.52 to 10.9) | 13.7 (9.96 to 23.9) | 3,588 (2,352 to 6,327) | 292 |
| `Deflater`, level 0 | noise | 9.79 (8.43 to 11.3) | 19.5 (14.0 to 22.3) | 3,662 (3,387 to 10,011) | 286 |
| `Deflater`, level 1 | words | 16.9 (14.8 to 29.2) | 55.0 (38.3 to 124) | 5,846 (4,851 to 8,483) | 179 |
| `Deflater`, level 1 | lines | 30.1 (23.2 to 47.7) | 41.3 (33.3 to 77.7) | 1,722 (1,652 to 4,821) | 609 |
| `Deflater`, level 1 | noise | 40.4 (28.9 to 46.4) | 77.0 (53.6 to 95.5) | 31,519 (25,162 to 48,399) | 33 |
| `Deflater`, level 6 | words | 18.6 (17.1 to 28.7) | 79.9 (64.9 to 116) | 49,720 (40,468 to 55,432) | 21 |
| `Deflater`, level 6 | lines | 34.6 (28.6 to 90.4) | 48.7 (40.8 to 103) | 4,325 (3,655 to 15,875) | 242 |
| `Deflater`, level 6 | noise | 44.3 (37.7 to 82.2) | 75.3 (59.8 to 89.7) | 32,236 (27,425 to 65,749) | 33 |
| `Deflater`, level 9 | words | 18.2 (15.4 to 27.1) | 101 (81.5 to 119) | 216,967 (205,667 to 273,523) | 5 |
| `Deflater`, level 9 | lines | 33.5 (28.6 to 38.0) | 72.8 (57.1 to 94.1) | 38,872 (26,334 to 71,971) | 27 |
| `Deflater`, level 9 | noise | 40.4 (28.0 to 148) | 77.2 (58.4 to 97.3) | 31,208 (26,311 to 76,651) | 34 |
| `Inflater` | words | 3.32 (2.69 to 4.36) | 9.70 (7.61 to 10.3) | 1,040 (981 to 1,460) | 1,008 |
| `Inflater` | lines | 2.81 (2.59 to 3.04) | 7.31 (5.65 to 9.32) | 710 (623 to 1,673) | 1,476 |
| `Inflater` | noise | 0.043 (0.030 to 0.051) | 0.10 (0.080 to 0.12) | 65.1 (54.2 to 85.5) | 16,108 |
| `GzipDecoder` | words | 3.28 (2.37 to 3.59) | 9.42 (8.37 to 12.5) | 1,072 (946 to 3,376) | 978 |
| `GzipDecoder` | lines | 2.58 (1.86 to 2.82) | 8.16 (5.84 to 9.49) | 1,144 (652 to 3,599) | 916 |
| `GzipDecoder` | noise | 0.15 (0.10 to 0.18) | 0.32 (0.28 to 0.35) | 107 (91.0 to 201) | 9,832 |
| `gzip::decompress` | words | 4.82 (4.28 to 8.13) | 10.9 (7.89 to 12.0) | 978 (814 to 2,363) | 1,072 |
| `gzip::decompress` | lines | 4.44 (3.52 to 7.41) | 9.81 (7.98 to 12.1) | 714 (658 to 3,523) | 1,469 |
| `gzip::decompress` | noise | 1.24 (1.09 to 1.39) | 1.60 (1.20 to 2.35) | 119 (88.2 to 180) | 8,825 |

These are the lengths in bytes of the gzip form of 1 MiB.

| Input | Level 1 | Level 6 | Level 9 |
| --- | --- | --- | --- |
| words | 214,062 | 150,109 | 141,091 |
| lines | 89,247 | 86,999 | 86,235 |
| noise | 1,048,754 | 1,048,754 | 1,048,754 |

`common_prefix_len` of equal slices takes
5.4 ns for 7, 2.7 ns for 15, 2.8 ns for 30 and 13.4 ns for 258 bytes.

### Comparison with the donor

The donor is PurRDF's `purrdf-deflate` at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`. It copies matches, compares
prefixes and hashes positions with vector and pointer kernels. This crate has
no unsafe code. Compared with those kernels on x86-64 it takes less time in
every row of the table but `noise`, when it decodes. There both copy stored
bytes and take the same time, except for 4 KiB in the build with fat LTO. There
this crate takes 3 to 4 percent more in two runs, at most 5 ns.

Both ran in turn in one process on the same input over 61 pairs of batches, and
both gave the same bytes. Each cell is the median of the ratio of a pair, this
crate to the donor, with its quartiles in brackets. A value below 1 means that
this crate takes less time. `text` is words, `binary` is records with counters
and floats, `noise` is random bytes and `repeat` is one phrase of 19 bytes again
and again. `native` is the build for the processor of the machine. `fat LTO` is
the `x86-64` build with `lto = "fat"` and one codegen unit.

| Operation | Input | `x86-64`, 4 KiB | `x86-64`, 1 MiB | `native`, 4 KiB | `native`, 1 MiB | fat LTO, 4 KiB | fat LTO, 1 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Encode, level 1 | text | 0.85 (0.84 to 0.86) | 0.84 (0.80 to 0.88) | 0.87 (0.76 to 0.92) | 0.88 (0.85 to 0.91) | 0.86 (0.84 to 0.89) | 0.81 (0.79 to 0.83) |
| Encode, level 1 | binary | 0.81 (0.80 to 0.82) | 0.83 (0.81 to 0.88) | 0.83 (0.73 to 0.94) | 0.87 (0.83 to 0.94) | 0.79 (0.77 to 0.82) | 0.82 (0.76 to 0.89) |
| Encode, level 1 | noise | 0.82 (0.79 to 0.83) | 0.76 (0.74 to 0.78) | 0.87 (0.84 to 0.89) | 0.78 (0.76 to 0.79) | 0.82 (0.77 to 0.84) | 0.73 (0.66 to 0.78) |
| Encode, level 1 | repeat | 0.94 (0.93 to 1.00) | 0.43 (0.42 to 0.44) | 0.91 (0.89 to 0.92) | 0.69 (0.67 to 0.72) | 0.95 (0.94 to 0.96) | 0.44 (0.35 to 0.45) |
| Encode, level 6 | text | 0.90 (0.82 to 0.95) | 0.89 (0.86 to 0.91) | 0.93 (0.88 to 0.99) | 0.90 (0.86 to 0.95) | 0.84 (0.81 to 0.87) | 0.87 (0.83 to 0.90) |
| Encode, level 6 | binary | 0.82 (0.79 to 0.84) | 0.92 (0.82 to 0.97) | 0.85 (0.83 to 0.89) | 0.90 (0.88 to 0.92) | 0.80 (0.79 to 0.82) | 0.88 (0.84 to 0.91) |
| Encode, level 6 | noise | 0.79 (0.76 to 0.83) | 0.76 (0.74 to 0.79) | 0.85 (0.83 to 0.87) | 0.78 (0.76 to 0.79) | 0.82 (0.82 to 0.83) | 0.73 (0.71 to 0.77) |
| Encode, level 6 | repeat | 0.79 (0.77 to 0.81) | 0.59 (0.57 to 0.62) | 0.75 (0.73 to 0.77) | 0.58 (0.56 to 0.61) | 0.82 (0.80 to 0.83) | 0.53 (0.52 to 0.60) |
| Encode, level 9 | text | 0.86 (0.84 to 0.90) | 0.90 (0.89 to 0.93) | 0.90 (0.84 to 0.96) | 0.90 (0.88 to 0.92) | 0.84 (0.80 to 0.86) | 0.89 (0.87 to 0.91) |
| Encode, level 9 | binary | 0.82 (0.81 to 0.84) | 0.90 (0.87 to 0.94) | 0.85 (0.81 to 0.89) | 0.89 (0.87 to 0.92) | 0.80 (0.77 to 0.82) | 0.88 (0.85 to 0.91) |
| Encode, level 9 | noise | 0.81 (0.76 to 0.82) | 0.76 (0.74 to 0.77) | 0.85 (0.82 to 0.88) | 0.77 (0.76 to 0.80) | 0.82 (0.80 to 0.84) | 0.74 (0.70 to 0.78) |
| Encode, level 9 | repeat | 0.79 (0.78 to 0.80) | 0.58 (0.57 to 0.59) | 0.75 (0.71 to 0.77) | 0.61 (0.58 to 0.64) | 0.81 (0.79 to 0.82) | 0.58 (0.52 to 0.61) |
| Decode | text | 0.67 (0.64 to 0.68) | 0.82 (0.74 to 0.86) | 0.76 (0.70 to 0.79) | 0.84 (0.80 to 0.90) | 0.65 (0.61 to 0.66) | 0.78 (0.72 to 0.91) |
| Decode | binary | 0.80 (0.75 to 0.84) | 0.87 (0.84 to 0.90) | 0.79 (0.76 to 0.81) | 0.84 (0.82 to 0.88) | 0.79 (0.74 to 0.82) | 0.88 (0.84 to 0.91) |
| Decode | noise | 0.99 (0.96 to 1.02) | 1.01 (0.94 to 1.06) | 1.00 (0.98 to 1.03) | 0.99 (0.94 to 1.05) | 1.03 (1.03 to 1.03) | 0.99 (0.97 to 1.01) |
| Decode | repeat | 0.52 (0.49 to 0.53) | 0.66 (0.62 to 0.71) | 0.58 (0.56 to 0.61) | 0.66 (0.62 to 0.69) | 0.50 (0.48 to 0.51) | 0.72 (0.70 to 0.76) |

The ratios are 0.43 to 1.01 in the `x86-64` build, 0.58 to 1.00 in the
`native` build and 0.44 to 1.03 in the build with fat LTO. A second run of
each build agrees, with 1.04 (1.02 to 1.06) for the one exception.

The lowest encoding ratios are those of `repeat`. Its matches are long, so the
move of the window is a large part of the donor's time: it lowers 65,536 entries
of the chains for each 32 KiB. This crate leaves them alone.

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
WebAssembly. They were not moved. No measurement of the donor on 64-bit Arm or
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
| `Deflater`, level 1 | words | 4 KiB | 38.0 (30.3 to 166) | 46.2 (31.4 to 285) | 1.06 |
| `Deflater`, level 1 | words | 1 MiB | 9,790 (7,479 to 40,853) | 9,761 (8,303 to 74,937) | 1.06 |
| `Deflater`, level 1 | lines | 4 KiB | 14.0 (9.91 to 21.8) | 14.2 (10.7 to 18.4) | 1.06 |
| `Deflater`, level 1 | lines | 1 MiB | 2,225 (1,563 to 4,687) | 2,341 (1,735 to 3,833) | 1.04 |
| `Deflater`, level 1 | noise | 4 KiB | 57.9 (48.6 to 80.8) | 56.3 (43.3 to 251) | 0.99 |
| `Deflater`, level 1 | noise | 1 MiB | 36,052 (29,992 to 57,667) | 36,285 (30,348 to 55,806) | 0.96 |
| `Deflater`, level 6 | words | 4 KiB | 99.5 (76.6 to 501) | 108 (79.6 to 432) | 1.04 |
| `Deflater`, level 6 | words | 1 MiB | 45,362 (38,554 to 65,348) | 46,025 (40,037 to 56,103) | 0.97 |
| `Deflater`, level 6 | lines | 4 KiB | 20.8 (14.5 to 25.0) | 22.0 (15.1 to 35.9) | 1.05 |
| `Deflater`, level 6 | lines | 1 MiB | 5,180 (3,336 to 8,382) | 5,211 (3,407 to 8,491) | 1.02 |
| `Deflater`, level 6 | noise | 4 KiB | 56.1 (46.9 to 147) | 59.3 (53.5 to 80.3) | 1.01 |
| `Deflater`, level 6 | noise | 1 MiB | 34,163 (28,033 to 41,788) | 35,055 (29,622 to 44,736) | 1.04 |
| `Deflater`, level 9 | words | 4 KiB | 97.5 (86.7 to 483) | 102 (85.8 to 384) | 0.97 |
| `Deflater`, level 9 | words | 1 MiB | 257,889 (219,677 to 299,866) | 254,796 (223,359 to 372,270) | 1.01 |
| `Deflater`, level 9 | lines | 4 KiB | 54.4 (32.0 to 68.0) | 54.2 (32.5 to 72.9) | 1.01 |
| `Deflater`, level 9 | lines | 1 MiB | 39,672 (30,467 to 81,146) | 38,551 (30,172 to 81,848) | 1.04 |
| `Deflater`, level 9 | noise | 4 KiB | 56.0 (51.0 to 121) | 61.3 (51.2 to 272) | 1.02 |
| `Deflater`, level 9 | noise | 1 MiB | 36,562 (31,607 to 42,202) | 35,061 (31,218 to 42,404) | 0.99 |
| `Inflater` | words | 4 KiB | 14.1 (12.2 to 38.5) | 13.8 (10.3 to 38.0) | 0.95 |
| `Inflater` | words | 1 MiB | 1,434 (1,091 to 1,726) | 1,361 (1,064 to 1,792) | 0.94 |
| `Inflater` | lines | 4 KiB | 10.1 (6.67 to 16.7) | 10.1 (8.82 to 26.8) | 0.99 |
| `Inflater` | lines | 1 MiB | 1,060 (996 to 1,962) | 1,079 (931 to 2,780) | 0.99 |
| `Inflater` | noise | 4 KiB | 0.13 (0.13 to 0.20) | 0.14 (0.12 to 0.18) | 1.00 |
| `Inflater` | noise | 1 MiB | 69.1 (63.4 to 90.6) | 69.1 (61.5 to 101) | 1.00 |

### 64-bit Arm

There is no kernel for Arm in this crate, so these are times of the portable
code. They are medians in microseconds, with the least and the greatest of 25
batches in brackets, in a release build for the default
`aarch64-unknown-linux-gnu` target. They come from one hosted run of the CI job
`NEON kernels` on the runner label `ubuntu-24.04-arm`, image
`ubuntu24-arm64/20261213.212`. No second run confirms them.

| Operation | Input | 512 bytes | 4 KiB | 1 MiB | MB/s at 1 MiB |
| --- | --- | --- | --- | --- | --- |
| `Deflater`, level 0 | words | 3.10 (3.06 to 3.14) | 13.6 (13.5 to 13.7) | 3,260 (3,237 to 3,278) | 322 |
| `Deflater`, level 0 | lines | 3.30 (3.25 to 3.37) | 13.6 (13.5 to 13.7) | 3,178 (3,153 to 3,207) | 330 |
| `Deflater`, level 0 | noise | 6.77 (6.74 to 6.82) | 17.7 (17.6 to 17.9) | 3,420 (3,399 to 3,451) | 307 |
| `Deflater`, level 1 | words | 11.3 (11.0 to 11.6) | 65.0 (61.6 to 67.7) | 4,105 (4,092 to 4,126) | 255 |
| `Deflater`, level 1 | lines | 42.4 (39.1 to 51.4) | 66.5 (64.6 to 69.3) | 1,287 (1,283 to 1,306) | 815 |
| `Deflater`, level 1 | noise | 61.0 (57.9 to 63.9) | 84.5 (75.0 to 89.1) | 19,792 (19,726 to 19,865) | 53 |
| `Deflater`, level 6 | words | 11.9 (11.7 to 12.3) | 89.8 (88.0 to 102) | 27,236 (27,213 to 27,299) | 38 |
| `Deflater`, level 6 | lines | 56.7 (54.4 to 60.3) | 69.2 (65.5 to 79.6) | 2,975 (2,969 to 2,992) | 353 |
| `Deflater`, level 6 | noise | 53.7 (51.9 to 60.3) | 78.0 (76.3 to 81.9) | 19,837 (19,748 to 19,890) | 53 |
| `Deflater`, level 9 | words | 11.9 (11.7 to 13.1) | 105 (101 to 109) | 119,927 (119,783 to 121,793) | 9 |
| `Deflater`, level 9 | lines | 57.3 (55.8 to 60.2) | 80.8 (73.3 to 88.7) | 19,475 (19,419 to 19,584) | 54 |
| `Deflater`, level 9 | noise | 53.5 (51.5 to 56.7) | 79.7 (76.9 to 91.8) | 19,853 (19,735 to 20,103) | 53 |
| `Inflater` | words | 2.14 (2.13 to 2.16) | 6.51 (6.49 to 6.55) | 651 (649 to 663) | 1,610 |
| `Inflater` | lines | 1.81 (1.78 to 1.81) | 5.27 (5.26 to 5.34) | 464 (462 to 473) | 2,261 |
| `Inflater` | noise | 0.043 (0.043 to 0.043) | 0.13 (0.13 to 0.14) | 56.7 (56.5 to 57.5) | 18,486 |
| `GzipDecoder` | words | 2.16 (2.16 to 2.18) | 6.69 (6.67 to 6.72) | 692 (690 to 697) | 1,516 |
| `GzipDecoder` | lines | 1.77 (1.77 to 1.78) | 5.41 (5.40 to 5.43) | 504 (501 to 517) | 2,081 |
| `GzipDecoder` | noise | 0.11 (0.11 to 0.11) | 0.37 (0.36 to 0.38) | 97.6 (97.0 to 99.1) | 10,739 |
| `gzip::decompress` | words | 3.13 (3.12 to 3.15) | 7.63 (7.57 to 7.72) | 696 (693 to 702) | 1,506 |
| `gzip::decompress` | lines | 2.73 (2.71 to 2.76) | 6.37 (6.35 to 6.41) | 507 (507 to 510) | 2,066 |
| `gzip::decompress` | noise | 0.90 (0.89 to 0.91) | 1.17 (1.16 to 1.18) | 99.3 (98.6 to 101) | 10,560 |

The encoder of that run lowers every entry of its chains at each move of the
window, once for 32 KiB of input after the first 64 KiB. This encoder does not,
so its times at 1 MiB on Arm are not measured. The decoder is the same.

`common_prefix_len` of equal slices takes
3.8 ns for 7, 1.6 ns for 15, 2.4 ns for 30 and 12.7 ns for 258 bytes
in that run.

### Machine and command

The machine of the other tables is an AMD Ryzen AI Max+ 395 with 93 GiB of
memory, Linux 7.3 and rustc 1.103.0-nightly (47a8f579a), one thread. Other work
kept the machine busy during the runs, which widens the spread. Compare the
rows of one table with each other, not one table with the next. Repeat the
first table with the command below.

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
