<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-deflate`

The cost of decoding follows the length of the output. The cost of encoding
follows the level and how the input repeats. See the [README](README.md) for
the items.

## Automatic

- The decoder reads eight bytes of input at once and takes several symbols
  from them. Two short literals that follow each other come from one entry of
  the table.
- A match is copied in whole arrays of 32 bytes. One from fewer than 32 bytes
  back takes arrays of 16, and one from fewer than 16 first widens its pattern.
- The encoder compares 16 bytes at a time to measure a match.
- Data that does not compress is stored, and a stored block is copied in one
  step in both directions.
- Decoded bytes go to the vector of the caller with one copy from the window,
  and the encoder writes to that vector without a buffer between them.
- With the `std` feature, `thin-rust-crc32` finds the checksum of a gzip
  member with the best instructions of the processor.

## Opt-in

- Keep one `GzipDecoder` or `Inflater` and one output buffer for many inputs.
  A warm decoder allocates nothing. The code tables of a short input take most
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
| `Deflater`, level 0 | words | 3.86 (3.31 to 4.18) | 13.9 (9.14 to 15.9) | 3,092 (2,876 to 3,898) | 339 |
| `Deflater`, level 0 | lines | 2.73 (2.69 to 4.73) | 11.2 (7.81 to 13.3) | 2,854 (1,890 to 3,099) | 367 |
| `Deflater`, level 0 | noise | 10.00 (6.41 to 11.4) | 19.0 (17.2 to 24.4) | 3,737 (2,335 to 4,711) | 281 |
| `Deflater`, level 1 | words | 13.5 (9.24 to 16.6) | 36.9 (35.5 to 52.0) | 6,514 (4,637 to 7,319) | 161 |
| `Deflater`, level 1 | lines | 20.9 (19.5 to 27.4) | 36.8 (28.3 to 49.4) | 1,439 (1,003 to 2,008) | 729 |
| `Deflater`, level 1 | noise | 28.7 (27.4 to 43.5) | 72.8 (68.9 to 78.7) | 34,353 (30,159 to 38,760) | 31 |
| `Deflater`, level 6 | words | 15.7 (15.1 to 17.0) | 84.3 (52.5 to 99.8) | 44,101 (36,324 to 52,048) | 24 |
| `Deflater`, level 6 | lines | 24.3 (22.4 to 33.2) | 28.4 (25.2 to 43.4) | 3,582 (2,752 to 4,516) | 293 |
| `Deflater`, level 6 | noise | 27.1 (26.4 to 38.7) | 73.4 (43.5 to 142) | 34,372 (26,587 to 37,516) | 31 |
| `Deflater`, level 9 | words | 10.8 (9.86 to 15.5) | 70.2 (50.9 to 81.8) | 182,967 (158,323 to 220,906) | 6 |
| `Deflater`, level 9 | lines | 23.4 (23.0 to 31.1) | 45.5 (39.0 to 68.4) | 19,784 (15,081 to 30,821) | 53 |
| `Deflater`, level 9 | noise | 39.8 (28.9 to 43.3) | 61.8 (49.3 to 80.5) | 29,755 (26,536 to 37,062) | 35 |
| `Inflater` | words | 9.05 (8.61 to 13.6) | 13.2 (9.43 to 14.8) | 682 (533 to 938) | 1,537 |
| `Inflater` | lines | 8.63 (8.52 to 13.7) | 10.3 (6.84 to 21.7) | 739 (553 to 956) | 1,418 |
| `Inflater` | noise | 0.032 (0.031 to 0.053) | 0.079 (0.063 to 0.12) | 54.1 (47.8 to 64.7) | 19,384 |
| `GzipDecoder` | words | 9.90 (8.42 to 13.2) | 13.6 (10.9 to 16.3) | 647 (564 to 975) | 1,621 |
| `GzipDecoder` | lines | 12.8 (8.02 to 13.5) | 10.1 (6.81 to 14.0) | 795 (582 to 1,106) | 1,319 |
| `GzipDecoder` | noise | 0.14 (0.11 to 0.21) | 0.28 (0.25 to 0.35) | 82.0 (78.2 to 115) | 12,793 |
| `gzip::decompress` | words | 14.9 (9.17 to 17.4) | 10.9 (8.50 to 16.3) | 719 (535 to 1,051) | 1,459 |
| `gzip::decompress` | lines | 14.5 (11.6 to 15.4) | 18.9 (13.1 to 23.1) | 823 (593 to 934) | 1,273 |
| `gzip::decompress` | noise | 1.28 (1.12 to 1.52) | 1.34 (0.84 to 1.57) | 85.4 (70.1 to 126) | 12,281 |

These are the lengths in bytes of the gzip form of 1 MiB.

| Input | Level 1 | Level 6 | Level 9 |
| --- | --- | --- | --- |
| words | 214,062 | 150,109 | 141,091 |
| lines | 89,247 | 86,999 | 86,235 |
| noise | 1,048,754 | 1,048,754 | 1,048,754 |

`common_prefix_len` of equal slices takes
5.8 ns for 7, 2.8 ns for 15, 2.9 ns for 30 and 7.2 ns for 258 bytes.

### No processor kernel

The crate has no unsafe code because no measured form gains more than the
spread of the batches.
Kernels for x86-64 that copy matches, compare prefixes and hash positions with
vector and pointer instructions were timed in turn with this code in one
process, over 42 batches each. Both forms give the same bytes. These are the
medians in microseconds for 1 MiB.

| Operation | Input | Processor kernels | This crate |
| --- | --- | --- | --- |
| Encode, level 1 | words | 6,540 | 5,880 |
| Encode, level 1 | lines | 1,167 | 1,052 |
| Encode, level 1 | noise | 25,517 | 23,506 |
| Encode, level 6 | words | 50,496 | 46,759 |
| Encode, level 6 | lines | 2,803 | 2,441 |
| Encode, level 6 | noise | 28,914 | 26,098 |
| Encode, level 9 | words | 180,572 | 172,792 |
| Encode, level 9 | lines | 20,099 | 19,350 |
| Encode, level 9 | noise | 32,321 | 29,680 |
| Decode | words | 764 | 703 |
| Decode | lines | 558 | 533 |
| Decode | noise | 49.9 | 51.6 |

The same safe code compiled for AVX2, BMI1, BMI2 and LZCNT, and entered by one
unsafe call around the whole encoder or decoder, takes 0.92 to 1.11 times as
long as the code compiled for `x86-64`, and mostly 0.99 to 1.02 times.

### WebAssembly

These are medians in microseconds under Node.js 27, with the least and the
greatest of 25 batches in brackets. A caller outside the repository timed the
calls from JavaScript, startup excluded. The inputs are of the same kinds.

| Operation | Input | 4 KiB | 1 MiB |
| --- | --- | --- | --- |
| `Deflater`, level 1 | words | 23.0 (15.8 to 34.0) | 8,236 (5,521 to 9,196) |
| `Deflater`, level 1 | lines | 14.6 (9.46 to 15.7) | 3,659 (2,366 to 4,148) |
| `Deflater`, level 1 | noise | 55.9 (34.6 to 63.5) | 41,295 (36,054 to 83,902) |
| `Deflater`, level 6 | words | 65.1 (41.3 to 76.8) | 49,296 (43,449 to 54,803) |
| `Deflater`, level 6 | lines | 19.3 (14.7 to 26.5) | 6,698 (4,976 to 7,565) |
| `Deflater`, level 6 | noise | 53.6 (51.6 to 81.6) | 39,918 (35,013 to 45,470) |
| `Deflater`, level 9 | words | 78.3 (49.8 to 84.8) | 217,316 (197,687 to 235,562) |
| `Deflater`, level 9 | lines | 54.8 (38.9 to 61.2) | 34,780 (28,141 to 46,392) |
| `Deflater`, level 9 | noise | 54.4 (36.1 to 86.6) | 38,192 (32,035 to 42,618) |
| `Inflater` | words | 16.4 (10.4 to 44.4) | 1,565 (1,291 to 1,673) |
| `Inflater` | lines | 14.8 (10.4 to 18.5) | 1,191 (899 to 1,772) |
| `Inflater` | noise | 0.12 (0.12 to 0.16) | 58.2 (50.1 to 66.9) |

### 64-bit Arm

No measurement on 64-bit Arm is recorded, so nothing is claimed for it. The CI
job `NEON kernels` runs the tests and the benchmark there.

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
- `inflate::decompress_with_limit` allocates no room for more than the limit.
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
