<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-deflate`

The cost of decoding follows the length of the output. The cost of encoding
follows the level and how the input repeats. See the [README](README.md) for
the items.

## Resources

Bound expansion and reuse the decoder window. Pass borrowed output to a
fallible sink. Use a gzip index for seeks and a chunk encoder for parallel writes.

## Automatic

- `zlib::compress` writes the header, compressed blocks and checksum to
  one vector. The decoder checks distances against the declared window
  and computes Adler-32 over the decoded slice.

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
- Level zero writes stored spans without tokens or code tables. A whole
  slice goes straight to its result. A stream cuts at 32,768 bytes and waits
  for 261 further bytes before exposing the cut. A flush or finish releases
  the pending bytes. A full block always leaves the final flag for the next
  block, even when that block is empty.
- The gzip decoder computes a header checksum only for members with `FHCRC`.
  It checks the data checksum of every member.
- Decoded bytes go to the vector of the caller with one copy from the window,
  and the encoder writes to that vector without a buffer between them.
- With the `std` feature, `thin-rust-crc32` finds the checksum of a gzip
  member with the best instructions of the processor.

## Opt-in

- Keep one `GzipDecoder` or `Inflater` and one output buffer for many inputs,
  and call `reset` before each. A warm decoder allocates nothing. The code
  tables of a short input take most of its time, so join small records into
  one stream.
- Reserve the output when you know its length and append with
  `inflate::decompress_into` or `gzip::decompress_into`.
- Send decoded slices directly to a fallible consumer with
  `Inflater::try_feed_with` or `GzipDecoder::try_feed_member_with`.
  Both lend the window without copying through an intermediate buffer.
- Keep a `Deflater` and call `restart` after finishing each raw stream.
  For gzip, call `gzip::append_member` with the same encoder for each member.
  Each new stream starts with an empty match history.
- To reserve before encoding, use `Deflater::try_new` and the `try_reserve`
  function of `deflate` or `gzip`. Compare `compress_bound` with your output
  budget first. Explicit flushes fall outside that bound.
- Choose level 1 for speed. Choose level 9 only for data that is written once
  and read often.
- Call `GzipDecoder::feed` to read a whole file. Call `feed_member` where the
  caller must decide about each member: it returns twice more for each one.
- Set `set_name_limit` and `set_comment_limit` for input that you do not trust.
  The decoder then stops at the limit instead of reading to the end of the text.
- Use raw DEFLATE where another layer already checks the data. It saves the
  checksum.
- Call `sync_flush` only where a reader waits for the bytes. Each call ends a
  block and adds an empty one.
- Without the `std` feature, state the processor features that
  `thin-rust-crc32` needs in the build target.

## Maximum throughput

### Literal runs, checksums and x86-64 inflation

The encoder looks for runs without an earlier four-byte key. It updates
the hash chains in order and stops before a possible match, a long chain
or a block decision. Reuse advances the position beyond the old history
and clears the hash heads only near wraparound. Adler-32 adds eight
independent columns of bytes, or sixteen in an AVX2 build. The weighted
sum counts complete rows before adding the within-row contributions.

With `std` on x86-64, the decoder checks BMI2 at runtime. Without `std`
it uses the build target. The only unsafe call enters the same symbol loop
compiled for BMI2 after the check. The portable loop handles other processors
and WebAssembly. Neither loop requires aligned buffers.

Times are median microseconds with quartiles for 256 KiB from the
`thin-rust-deflate-baseline` input generator. Each row measures the whole
slice operation, including result allocation. The middle column of times
uses the portable build of 0.1.5 without its default feature. The other
two use `std`. For raw inflation, the input is the raw stream from 0.1.4
at level 6.

| Operation and input | 0.1.4 | 0.1.5 portable | 0.1.5 with dispatch |
| --- | --- | --- | --- |
| Raw encode, level 1, noise | 6388 (6360 to 6414) | 4560 (4527 to 4572) | 4543 (4523 to 4570) |
| Raw encode, level 6, noise | 5615 (4654 to 5701) | 4173 (3938 to 4218) | 4222 (4091 to 4273) |
| Raw encode, level 6, lines | 858 (848 to 870) | 859 (833 to 863) | 867 (859 to 875) |
| Zlib encode, level 0, noise | 82.3 (80.6 to 85.2) | 25.2 (24.8 to 25.4) | 24.6 (24.5 to 25.3) |
| Inflate words | 210 (206 to 213) | 200 (197 to 202) | 182 (179 to 185) |
| Inflate lines | 150 (149 to 151) | 146 (145 to 147) | 133 (132 to 134) |
| Inflate noise | 10.1 (10.0 to 10.3) | 10.2 (10.1 to 10.3) | 10.1 (10.0 to 10.3) |

BMI2 reduces time for coded blocks on this processor. Stored blocks
bypass the symbol loop. The comparison rotates the three builds in one
process on one core for 21 batches after three warmups. A batch holds
16 calls for inflation and zlib and one for raw compression. All three
results agree. With one reused encoder and destination, appending the
53 bytes of `small repeated buffer data small repeated buffer data` with
`gzip::append_member` at level 6 takes 1.78 microseconds (1.77 to 1.81)
against 2.60 (2.54 to 2.64) in 0.1.4, over 15 alternating pairs of
500 calls after two warmups.

### Dense streams and parallel gzip

`deflate::compress_dense` compares complete streams. On the first 64 KiB
of the 4 MiB inputs below the level 9 and dense lengths in bytes are
9412 and 9099 for words, 5492 and 4021 for lines and 65548 and 65546
for noise. Budget a second pass and up to 4096 candidates per position.
The fixed prices bound the search objective to each span.

The table gives median milliseconds with quartiles for 4 MiB in 0.1.5.
Compression uses a reused `gzip::ChunkEncoder` at level 1. The index
covers a gzip file from 0.1.4 at level 6. The time for a full indexed
read excludes initial validation. Chunk size and minimum checkpoint
spacing are 256 KiB. Each pair alternates which call runs first. The
15 pairs follow two warmups. The thread budget includes the caller.
Both encodings agree and reads reproduce the source.

| Operation | One thread | Four threads |
| --- | --- | --- |
| Compress words | 20.9 (20.3 to 22.5) | 16.6 (12.4 to 22.2) |
| Compress lines | 5.35 (5.03 to 6.07) | 3.30 (3.10 to 4.49) |
| Read words | 2.93 (2.81 to 3.03) | 1.92 (1.14 to 3.30) |
| Read lines | 1.95 (1.84 to 2.04) | 1.41 (1.19 to 1.65) |
| Read noise | 0.26 (0.25 to 0.26) | 0.34 (0.27 to 0.45) |

Stored noise takes longer with four threads. Prefer sequential decoding
for a single pass and for small reads. Each checkpoint holds up to
32 KiB of history plus the decoder state and code tables. Each active
read needs a decoder. A chunk encoder keeps one output buffer and one
encoder per worker used so far.

Both comparisons use a Ryzen AI Max+ 395 with 93 GiB of memory on Linux
7.3.8, rustc 1.103.0-nightly (`47a8f579a`) and Cargo 1.103.0-nightly
(`27b02cce6`). The caller and libraries build directly with `rustc
--edition=2024 -C opt-level=3` for the default `x86_64-unknown-linux-gnu`
target. The two package versions use the same dependency sources from
the workspace lockfile at `e2a62e7`. The decoder comparison changes the
deflate feature alone. Wall times include contention on a shared host.

### Research and design limits

- [Bit-Optimal Lempel-Ziv compression, sections 3 and 4](https://arxiv.org/abs/0802.0835)
  models a parse as a shortest path. Here a vertex is a byte position.
  An edge emits a literal or a match. A farther match pays at least as many
  fixed distance bits, so only newly reachable lengths need pricing.
  The search stops at span and chain limits. It estimates fixed-code costs
  and then compares actual output lengths, including headers and padding.
  It makes no claim of optimality for dynamic Huffman codes.
- [Rapidgzip, section 3](https://arxiv.org/abs/2308.08955) describes
  indexed seeking and parallel decoding. This index records the compressed
  cursor, uncompressed offset and history together with the bit buffer,
  code tables and running checksum. Draining pending output before saving
  a checkpoint allows a read to resume inside a block. A sequential
  validation pass establishes the boundaries. There is no speculative
  block search, persistent index or speedup for initial validation.
- [pigzpp, section 3.3](https://arxiv.org/abs/2608.24153) describes
  parallel compression with preceding history and ordered checksum
  combination. Here each worker processes consecutive chunks and keeps
  its buffers between calls. An explicit flush aligns nonfinal chunks.
  Only the final chunk ends the stream. Combining CRCs over the worker
  spans in order gives one trailer regardless of scheduling.

### Processor and alignment experiments

The following exploratory measurements use the same host and compiler
as the 0.1.5 comparisons above. They use the 0.1.4 code at `730ad8c`,
one pinned thread and `rustc -C opt-level=3`. They describe that machine.
They give no performance estimate for Intel, Arm or WebAssembly.

- **Target features.** Compile the library for `x86-64`, `x86-64-v3` and
  `native` with the same dependencies. Rotate the three calls over 21
  rounds with the same 128 KiB benchmark inputs. For the raw level 6
  stream of words, median inflation times in microseconds were 136, 117
  and 113. For lines they were 91, 81 and 79. For noise all three took
  about 7. The builds change several features together. The separate
  comparison above evaluates the shipped BMI2 path.
- **Buffer placement.** Compress 18,000 lines at level 6. Each line is
  `http://example.org/{r} foo bar {i}` followed by a newline, with `i`
  starting at zero and `r` equal to `i` modulo 997. Move the same 85,415
  compressed bytes to each of the 64 offsets in a cache line and reuse
  one inflater and output vector. Across 21 rounds per offset the aligned
  median was 310 microseconds. The median of all offset medians was 309,
  with the middle 80 percent between 308 and 312. For 5,000 comparisons
  of equal 258-byte prefixes with the second buffer fixed, the aligned
  median was 24.6 microseconds against 26.0 across offsets. Moving every
  input to an aligned copy has no demonstrated benefit for inflation.
- **Adler-32.** With a 1 MiB buffer aligned to 64 bytes, the scalar loop
  and prototypes with 8, 16 and 32 columns gave 2.9, 10.2, 3.9 and
  8.1 GB/s for `x86-64`. A `native` build gave 2.9, 3.2, 14.3 and
  21.0 GB/s. These are checksum-only medians across 13 rotating rounds.
  On 64-byte slices the 32-column native prototype fell to 2.1 GB/s
  against 8.1 for 16 columns. The shipped version selects 16 columns
  for an AVX2 build and 8 otherwise.

### PNG filtering experiment

Make 256 rows of 512 RGB pixels with coordinates starting at zero. Take
the low byte of each of `x`, `y` and `(x + y) / 2` with integer division.
Prefix each row with its filter byte. For
[PNG Sub](https://www.w3.org/TR/png-3/#9Filters), subtract the preceding
pixel in each channel modulo 256, taking zero before the first pixel of
each row. Pass all 393,472 bytes to `zlib::compress` in one call.

| Row filter | Level 1 bytes | Level 6 bytes | Level 9 bytes |
| --- | --- | --- | --- |
| None | 337888 | 337888 | 337888 |
| Sub | 3183 | 1829 | 1626 |

These are zlib payload sizes for one synthetic gradient with 0.1.4. The
image writer chooses a filter before compression. Measure representative
images before generalizing the result.

### Compatibility experiments

Compare 0.1.5 with 0.1.4 at all ten levels for a whole zlib slice and for
raw streams written in 197-byte parts. Flush after each part whose
zero-based index modulo 37 is one. The 510 input and level pairs gave
identical bytes in each format. The 51 inputs cover random bytes, runs
within noise and an alphabet of eleven values. Lengths include zero and
the boundaries around 4 KiB, 32 KiB and 64 KiB. The comparison also
passed with AVX2 enabled. Zlib 1.3.1 decoded all 51 dense outputs and
all 51 gzip files made with 4 KiB chunks and a budget of three workers.
Each gzip file contained exactly one member.

### Stored output and reuse

For 32 KiB of input, these are the times in nanoseconds for a new `Deflater`,
one `write`, `finish` and drop. The caller reuses an output vector with
32,896 bytes of capacity. The inputs are 32,768 copies of `a` and 32,768
bytes of noise. To reproduce the noise, start a `u64` at one. For each byte
multiply by `0x5851_f42d_4c95_7f2d`, add one modulo 2^64 and take bits
33 through 40, with bit zero the least significant.

| Level | Input | 0.1.0 median (range) | 0.1.1 median (range) |
| --- | --- | --- | --- |
| 0 | Repeated | 122,972 (76,858 to 147,871) | 1,315 (1,130 to 1,572) |
| 0 | Noise | 125,201 (81,906 to 145,432) | 1,285 (1,152 to 1,361) |
| 6 | Repeated | 72,936 (63,206 to 76,211) | 73,803 (62,888 to 90,495) |
| 6 | Noise | 679,324 (497,646 to 728,621) | 651,062 (458,407 to 732,784) |

The ranges at level 6 overlap. The comparison supports a speedup at level
zero. The two versions ran in one process over 21 pairs of batches,
alternating which ran first. Each version warmed up for 30 ms and used one
sixth of that call count per batch, rounded down. The caller checked equal
output outside the timing. Separate checks compared every level with 0.1.0
across writes and explicit flushes. Python with zlib 1.3.1 decoded 2,490 raw
streams and 690 files of three gzip members each.

The allocation counts below come from separate calls under
`thin-rust-alloc-probe` with `CurrentThreadWindow`. A resize counts once and
charges the new size. Held bytes are the change in live bytes. The peak is
the span of live bytes within the call. The constructor and the first
`write` with `finish` have separate windows. The last two rows include the
owned result. All other rows use the caller's preallocated vector.

| Level and operation | Input | 0.1.0 calls / requested / held / peak | 0.1.1 calls / requested / held / peak |
| --- | --- | --- | --- |
| 0, `new` | Either | 2 / 82,448 / 82,448 / 82,448 | 1 / 33,028 / 33,028 / 33,028 |
| 0, first stream | Either | 3 / 229,432 / 114,716 / 131,104 | 0 / 0 / 0 / 0 |
| 6, `new` | Either | 4 / 344,592 / 344,592 / 344,592 | 4 / 344,588 / 344,588 / 344,588 |
| 6, first stream | Repeated | 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 |
| 6, first stream | Noise | 3 / 229,432 / 114,716 / 131,104 | 3 / 229,376 / 114,688 / 131,072 |
| 0, `deflate::compress` | Either | 7 / 361,224 / 32,896 / 230,060 | 1 / 32,778 / 32,778 / 32,778 |
| 0, `gzip::compress` | Either | 7 / 361,224 / 32,896 / 230,060 | 1 / 32,796 / 32,796 / 32,796 |

In 0.1.1, restarting and writing the same input again cost zero calls at
both levels. So did appending a gzip member with that encoder. `try_new`
requested 33,028 bytes at level zero and 459,276 bytes at level 6. No
further allocation was needed with the reserved destination.

The comparison uses the crate at `5795849` and the 0.1.1 source, with the
same local dependencies from that revision. A standalone caller compiled
both directly with `rustc -C opt-level=3 -D warnings`, the `std` feature and
the default `x86_64-unknown-linux-gnu` target. One thread ran on an AMD
Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3.8 and rustc
1.103.0-nightly (`47a8f579a`). The installed Cargo was 1.103.0-nightly
(`27b02cce6`).

### Members and header limits

These are ratios of the time of `GzipDecoder` in 0.1.2 to that in 0.1.1, for a
`reset` and one call with the whole file. A value below 1 means that 0.1.2
takes less time. Each cell is the median over 121 pairs of batches with its
quartiles in brackets. Both versions ran in turn in one process, and both gave
the same bytes. The inputs are those of the next table at level 6. The last row
is a file of stored members, half of them with a name of 18 bytes.

| Input | Length | `feed` | `feed_to_vec` |
| --- | --- | --- | --- |
| words | 512 bytes | 0.95 (0.93 to 0.98) | 0.95 (0.93 to 0.97) |
| lines | 512 bytes | 0.93 (0.91 to 0.95) | 0.94 (0.92 to 0.96) |
| noise | 512 bytes | 0.90 (0.89 to 0.92) | 0.94 (0.93 to 0.96) |
| words | 4 KiB | 1.00 (0.97 to 1.02) | 0.99 (0.97 to 1.01) |
| lines | 4 KiB | 0.97 (0.94 to 0.98) | 0.97 (0.95 to 0.98) |
| noise | 4 KiB | 1.00 (0.97 to 1.01) | 0.97 (0.95 to 0.98) |
| words | 1 MiB | 1.00 (0.98 to 1.01) | 1.00 (0.97 to 1.03) |
| lines | 1 MiB | 0.98 (0.97 to 1.00) | 0.99 (0.92 to 1.07) |
| noise | 1 MiB | 0.97 (0.95 to 0.99) | 0.98 (0.92 to 1.04) |
| 100 members | 64 bytes each | 0.84 (0.82 to 0.87) | 0.90 (0.87 to 0.94) |

The `feed` column used one output buffer that both versions share. With a
buffer for each version, `noise` at 512 bytes gave 1.01 (0.99 to 1.03), and
1.06 when the same program ran again. The same comparison of 0.1.1 with itself
gave medians of 0.99 to 1.03.

The last row is a gain in every build measured. Two other builds of the same
two sources gave 0.77 to 0.93 for files of many stored members. For one member
of `words` or `lines` at 512 bytes and at 4 KiB the ratio follows the build and
not the source. A default Cargo release build gave 1.05 for `words`, 1.06 for
`lines` and 0.88 for `noise` at 512 bytes. A build with link-time optimization
gave 1.01, 1.01 and 0.93. With 24 placements of the buffers the first build
stayed slower for `words` (1.02 to 1.07) and faster for `noise` (0.86 to 0.91),
so placement is not the cause. A difference of about 7 percent either way for
`words` and `lines` is therefore no gain and no loss. In four builds 0.1.2
executes no more instructions than 0.1.1 on any of ten inputs, with ratios of
0.91 to 1.00.

A standalone caller compiled both versions in one release build for the
default `x86_64-unknown-linux-gnu` target, on the machine named below, under
load. It also compared the gzip members that both versions write for the three
kinds of input at six lengths and all ten levels. They were equal.

### Baseline for 0.1.0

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
prefixes and hashes positions with vector and pointer kernels. The measured portable build uses safe Rust. Compared with those kernels on x86-64 it takes less time in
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
| `Deflater`, level 0 | words | 2.84 (2.83 to 2.86) | 12.7 (12.6 to 12.8) | 3,113 (3,082 to 3,150) | 337 |
| `Deflater`, level 0 | lines | 3.05 (3.04 to 3.08) | 12.9 (12.8 to 13.0) | 3,052 (3,003 to 3,070) | 344 |
| `Deflater`, level 0 | noise | 6.61 (6.59 to 6.65) | 16.8 (16.7 to 17.2) | 3,272 (3,231 to 3,299) | 320 |
| `Deflater`, level 1 | words | 12.2 (11.5 to 12.6) | 72.6 (70.5 to 85.2) | 3,862 (3,837 to 3,904) | 272 |
| `Deflater`, level 1 | lines | 52.1 (50.7 to 57.6) | 71.4 (68.9 to 77.5) | 1,053 (1,049 to 1,067) | 996 |
| `Deflater`, level 1 | noise | 57.6 (55.8 to 60.0) | 88.5 (80.5 to 97.2) | 16,073 (15,932 to 16,265) | 65 |
| `Deflater`, level 6 | words | 13.2 (12.9 to 14.4) | 104 (102 to 110) | 24,497 (24,468 to 24,547) | 43 |
| `Deflater`, level 6 | lines | 61.1 (57.7 to 65.1) | 74.7 (72.0 to 79.7) | 2,664 (2,643 to 2,694) | 394 |
| `Deflater`, level 6 | noise | 58.0 (56.3 to 62.6) | 83.7 (81.1 to 88.8) | 16,000 (15,864 to 16,202) | 66 |
| `Deflater`, level 9 | words | 13.2 (13.0 to 13.4) | 107 (104 to 114) | 106,895 (106,818 to 107,053) | 10 |
| `Deflater`, level 9 | lines | 54.8 (51.0 to 65.0) | 80.5 (76.6 to 90.0) | 17,995 (17,940 to 18,062) | 58 |
| `Deflater`, level 9 | noise | 67.8 (59.6 to 70.8) | 83.5 (79.1 to 98.7) | 16,075 (15,992 to 16,253) | 65 |
| `Inflater` | words | 2.15 (2.14 to 2.17) | 6.42 (6.39 to 6.44) | 656 (651 to 664) | 1,598 |
| `Inflater` | lines | 1.78 (1.77 to 1.80) | 5.29 (5.26 to 5.31) | 465 (463 to 479) | 2,253 |
| `Inflater` | noise | 0.042 (0.042 to 0.042) | 0.13 (0.13 to 0.13) | 57.5 (56.9 to 59.4) | 18,250 |
| `GzipDecoder` | words | 2.13 (2.12 to 2.14) | 6.55 (6.51 to 6.59) | 698 (692 to 704) | 1,502 |
| `GzipDecoder` | lines | 1.73 (1.73 to 1.74) | 5.39 (5.38 to 5.40) | 505 (502 to 512) | 2,075 |
| `GzipDecoder` | noise | 0.11 (0.11 to 0.12) | 0.39 (0.38 to 0.39) | 98.8 (97.8 to 100) | 10,617 |
| `gzip::decompress` | words | 3.17 (3.14 to 3.22) | 7.54 (7.49 to 7.59) | 704 (697 to 710) | 1,490 |
| `gzip::decompress` | lines | 2.75 (2.72 to 2.79) | 6.39 (6.35 to 6.43) | 510 (505 to 516) | 2,058 |
| `gzip::decompress` | noise | 0.92 (0.90 to 0.94) | 1.17 (1.16 to 1.20) | 99.9 (98.6 to 101) | 10,499 |

`common_prefix_len` of equal slices takes
3.6 ns for 7, 1.6 ns for 15, 2.5 ns for 30 and 12.7 ns for 258 bytes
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
- `Deflater::max_live_heap_bytes(level)` bounds the encoder buffers at
  33,028 bytes for stored streams and 459,276 bytes at the other levels.
  Those levels hold a 66,060-byte window and up to 128 KiB each for hash
  heads, chain links and tokens. The bounds exclude the inline state and
  output. A whole input at level zero needs only the result allocation.
- For `n` bytes without explicit flushes, `deflate::compress_bound` allows
  `n + 6 * (1 + n / 4096 + n / 65535)` bytes with integer division. A cut
  consumes at least 4,096 bytes. Each additional stored piece needs 65,535
  bytes before it. Each piece adds at most 42 bits, covered by six bytes.
  The gzip bound adds 18 bytes for the header and trailer.
- A result under a limit gets no room for more bytes than the limit admits.
  While it grows, the old and the new buffer exist together.
- To decode without a whole output in memory, pass a small buffer to the
  `feed` operation of a decoder again and again.
- `tests/allocations.rs` checks encoder storage. The cases in
  `tests/conformance/round_trips.rs` check the output bounds.

## Trade-offs

- `Deflater::new` starts with 4,096 token slots at levels 1 through 9.
  `try_new` reserves all 32,768 slots up front. The first choice saves
  space for short or highly compressible streams. The second lets the
  caller handle a reservation failure before writing a byte.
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
