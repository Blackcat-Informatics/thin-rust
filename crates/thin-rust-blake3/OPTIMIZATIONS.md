<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-blake3`

BLAKE3 cuts a message into chunks of 1,024 bytes and joins them in a binary
tree. A chunk is hashed block by block, 64 bytes at a time. Different chunks do
not wait for each other, so several run side by side in the lanes of a vector.
See the [README](README.md) for the items.

## Resources

Hash records without heap storage. Use a direct reader for long output or
spend one extra block on buffered short reads. The caller supplies workers.

## Automatic

- Chunks run side by side: sixteen with AVX-512, eight with AVX2, four with SSE2,
  NEON or `simd128`. The standard library detects the features once, and each
  later call reads its stored answer.
- A group of lanes costs the same for one chunk as for all of them. The few
  chunks of a short message, and of the end of a long one, therefore run one
  after the other.
- A tree of two to four chunks fills few lanes. AVX-512 then holds each chunk in
  a quarter of its vectors, and AVX2 uses 128-bit vectors.
- A single compression runs on the general registers of every target. No vector
  form was faster on one.
- Whole subtrees are read where they lie. A hasher copies only what is left
  after the last one.
- Output is computed side by side from two blocks on, and from three on Arm.
- `hash_batch` weighs each group of messages. It runs them in lanes when that is
  faster, and one after the other otherwise.

## Opt-in

- Hash a message that you hold whole with one call of `hash`.
- Give a stream parts of 16 KiB or more. `Hasher` then hashes them where they
  lie. It gathers shorter parts in its buffer first.
- Take `RecordHasher` for records of up to 1,024 bytes, because it is smaller
  and quicker to make. It hashes long messages in short parts one chunk at a
  time.
- Put many short messages into one `hash_batch`, with messages of like length
  next to each other.
- Keep a `DeriveKeyContext` for many keys in one context. Its `streaming()`
  method starts a `RecordHasher` or `Hasher` without hashing the context again.
- For repeated short reads call `finalize_xof().buffered()`. Keep the
  direct reader for a stream of whole blocks.
- Implement `Join` with your own workers and pass it to `hash_with_join` for a
  message of several hundred KiB or more. A least piece of 256 KiB keeps every
  piece as long as AVX-512 takes at once.
- Without the `std` feature, state the processor features in the build target,
  such as `-C target-feature=+avx512f,+avx2`. The levels `x86-64-v3` and
  `x86-64-v4` include those of AVX2 and AVX-512.
- Build for WebAssembly with `-C target-feature=+simd128`.

## Maximum throughput

### Short and aligned output reads

In 0.1.1, reading 64 consecutive bytes one at a time generates 64 output
blocks with the direct reader and one with the buffered reader. A single
64-byte read generates one block either way. An instrumented build counts
zero for an empty read and for a second read within a saved block after
a seek. A 64 KiB aligned read generates 1,024 blocks through the ordinary
output path.

The uninstrumented caller starts both readers at zero for `abc` and reads
consecutive output without seeking. The times are median nanoseconds to
fill one destination, with the least and greatest over 25 alternating
pairs of samples after five warm-ups.

| Reads per destination | Destinations per sample | Direct | Buffered |
| --- | --- | --- | --- |
| 64 of one byte | 1,000 | 7,370 (5,658 to 8,513) | 733 (420 to 865) |
| One of 64 bytes | 10,000 | 120 (100 to 141) | 123 (105 to 141) |
| One of 64 KiB | 64 | 21,077 (17,132 to 22,392) | 20,496 (16,862 to 22,620) |

One thread runs `X86Avx512` with `black_box` on destinations and results,
on a shared AMD Ryzen AI Max+ 395 with 93 GiB, x86-64 Linux 7.3 and rustc
1.103.0-nightly (`47a8f579a`, `-O`, default target features). The ranges
overlap for both aligned sizes.

### Whole messages

These are medians in nanoseconds for one call, with the least and the greatest
of 25 batches in brackets. The build is release for the default `x86-64`
target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Operation | 64 bytes | 1 KiB | 1,025 bytes | 2 KiB | 4 KiB | 16 KiB | 64 KiB | 1 MiB | 16 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 83 (80 to 115) | 1,344 (1,268 to 2,462) | 1,927 (1,426 to 2,968) | 1,996 (1,960 to 2,514) | 2,160 (2,084 to 3,218) | 2,134 (1,872 to 2,828) | 7,751 (5,958 to 9,398) | 117,423 (98,004 to 142,101) | 4,299,045 (3,315,155 to 6,251,824) |
| `X86Avx2` | 80 (79 to 98) | 1,290 (1,243 to 2,071) | 1,455 (1,415 to 3,155) | 2,657 (2,608 to 4,013) | 3,131 (3,039 to 3,914) | 4,971 (4,460 to 6,863) | 16,871 (14,881 to 23,293) | 312,390 (248,356 to 362,814) | 7,033,623 (6,086,503 to 12,602,163) |
| `X86Sse2` | 98 (80 to 133) | 1,581 (1,260 to 2,173) | 1,667 (1,617 to 2,610) | 2,622 (2,573 to 3,896) | 2,984 (2,878 to 3,231) | 9,386 (7,717 to 11,835) | 39,031 (33,208 to 47,740) | 781,186 (734,517 to 930,142) | 12,190,805 (11,864,855 to 18,148,333) |
| `Portable` | 81 (81 to 127) | 1,341 (1,296 to 1,956) | 1,554 (1,469 to 2,118) | 2,765 (2,675 to 3,748) | 5,997 (5,420 to 8,302) | 17,981 (16,073 to 30,169) | 69,608 (59,589 to 110,847) | 1,434,291 (1,405,157 to 2,125,456) | 23,013,433 (22,597,996 to 28,588,151) |
| `hash` | 80 (78 to 84) | 1,337 (1,242 to 1,936) | 1,464 (1,405 to 2,102) | 1,990 (1,951 to 2,505) | 2,095 (2,074 to 2,244) | 2,028 (1,857 to 3,461) | 7,297 (7,012 to 8,550) | 153,744 (144,319 to 178,408) | 4,663,916 (3,165,432 to 7,101,272) |
| `keyed_hash` | 85 (81 to 121) | 1,458 (1,258 to 1,890) | 1,796 (1,447 to 2,532) | 2,011 (1,955 to 2,537) | 2,099 (2,081 to 2,206) | 2,115 (1,804 to 2,421) | 6,777 (6,429 to 7,634) | 166,035 (144,352 to 194,785) | 4,080,964 (2,842,033 to 7,030,054) |
| `Hasher`, one `update` | 190 (186 to 323) | 1,541 (1,373 to 2,444) | 1,764 (1,541 to 2,449) | 2,194 (2,091 to 2,829) | 2,341 (2,221 to 2,422) | 2,247 (2,015 to 3,293) | 7,157 (5,968 to 10,422) | 149,100 (145,757 to 181,564) | 3,154,863 (2,721,456 to 3,691,552) |
| `RecordHasher`, one `update` | 147 (105 to 184) | 1,491 (1,302 to 2,121) | 1,625 (1,458 to 2,322) | 2,047 (1,993 to 3,260) | 2,199 (2,115 to 3,120) | 2,100 (1,837 to 2,780) | 7,695 (5,955 to 9,094) | 146,340 (144,481 to 162,916) | 3,497,482 (3,030,107 to 4,732,844) |

A build for a newer processor changes the code of each path. These are the
medians of a build for the processor of the machine, `target-cpu=native`.

| Path | 64 bytes | 1 KiB | 1,025 bytes | 2 KiB | 4 KiB | 16 KiB | 64 KiB | 1 MiB | 16 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 99 | 1,660 | 2,194 | 2,089 | 1,608 | 2,608 | 9,563 | 159,736 | 3,385,124 |
| `X86Avx2` | 81 | 1,608 | 1,881 | 2,276 | 2,318 | 4,708 | 17,871 | 297,369 | 6,425,538 |
| `X86Sse2` | 98 | 1,707 | 1,959 | 2,291 | 2,379 | 8,759 | 34,257 | 556,954 | 10,669,662 |
| `Portable` | 105 | 1,570 | 1,928 | 2,822 | 7,147 | 27,295 | 96,817 | 1,481,442 | 32,890,720 |

The time of a kernel moves in steps. A message of 1,281 bytes costs AVX-512
about as much as one of 4 KiB.

### Where the lanes start

A group of lanes that is mostly idle takes longer than its chunks one after the
other. These are the most bytes that a path hashes one chunk at a time:

| Path | Whole message | End of a longer one |
| --- | --- | --- |
| `X86Avx512` | 1,280 | 1,664 |
| `X86Avx2` | 2,176, or 1,728 with `avx512vl` | 2,176, or 1,536 with `avx512vl` |
| `X86Sse2` | 2,176, or 1,728 with `avx512vl` | 2,176, or 1,728 with `avx512vl` |
| `Wasm32Simd128` | 2,240 | 2,240 |
| `Aarch64Neon` | 2,688 | 2,688 |

A build with `avx512vl` in its target, as `native` is here, has a rotation
instruction and twice the registers for the vectors of the four and the eight
lanes. Their group costs less there, so it gains earlier.

This is the time of the shortest messages in lanes divided by the time of the
same path one chunk at a time. Each is the median of 15 runs, and a run takes the
best of 3,000 batches, in turn with the other. The best times come close to those
of a free core. The build `x86-64-v3` has AVX2 and no AVX-512. The last column is
the time that the lanes would take at the longest message without them:

| Path | Build | Starts after | +1 | +64 | +65 | +128 | +256 | +512 | Without |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | `x86-64` | 1,280 | 1.13 | 1.09 | 1.08 | 1.08 | 0.99 | 0.85 | 1.19 |
| `X86Avx512` | `x86-64-v3` | 1,280 | 1.13 | 1.12 | 1.07 | 1.05 | 0.97 | 0.85 | 1.18 |
| `X86Avx512` | `native` | 1,280 | 1.13 | 1.10 | 1.07 | 1.07 | 0.99 | 0.86 | 1.17 |
| `X86Avx2` | `x86-64` | 2,176 | 1.01 | 1.01 | 0.98 | 0.98 | 0.94 | 0.85 | 1.05 |
| `X86Avx2` | `x86-64-v3` | 2,176 | 0.97 | 0.97 | 0.94 | 0.95 | 0.90 | 0.82 | 1.00 |
| `X86Avx2` | `native` | 1,728 | 0.98 | 0.97 | 0.94 | 0.95 | 0.89 | 0.79 | 1.01 |
| `X86Sse2` | `x86-64` | 2,176 | 1.02 | 1.02 | 0.99 | 0.99 | 0.94 | 0.85 | 1.04 |
| `X86Sse2` | `x86-64-v3` | 2,176 | 0.98 | 0.98 | 0.96 | 0.96 | 0.91 | 0.82 | 1.00 |
| `X86Sse2` | `native` | 1,728 | 0.97 | 0.97 | 0.94 | 0.94 | 0.88 | 0.79 | 1.00 |

On a free core the lanes of `X86Avx512` lose 13 percent at 1,281 bytes, 8 percent
at 1,408 and 3 percent at 1,472. From 1,473 bytes on both take about the same
time, and from 1,537 on the lanes gain. They start at 1,281 bytes all the same,
because they gain more than they lose there beside each neighbour in the next
table.

The four lanes of the default build lose 2 percent from 2,177 to 2,240 bytes. One
block more and they gain. At the end of a longer message the first lengths in
lanes take 0.98 to 1.05 of the time.

The other thread of the core changes these figures, and what it runs decides how.
Here it runs `hash` without a pause, in one of two forms. The first is `Portable`
on messages of 1 KiB, which works on the general registers. The second is
`X86Avx512` on messages of 64 KiB, which works in vectors. Each column is the time
of one chunk after the other, divided by that of the lanes or by that of the
source of the move. Above 1.00 one chunk at a time is the slower. The figures are
from the medians of the default build, and three runs agree within 0.03:

| Path | Bytes | `Portable` beside: by lanes | By source | `X86Avx512` beside: by lanes | By source |
| --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 1,280 | 1.47 | 1.35 | 1.22 | 0.78 |
| `X86Avx512` | 1,281 | 1.55 | 1.42 | 1.28 | 0.82 |
| `X86Avx512` | 1,408 | 1.62 | 1.48 | 1.33 | 0.85 |
| `X86Avx512` | 1,472 | 1.69 | 1.55 | 1.39 | 0.89 |
| `X86Avx512` | 1,536 | 1.76 | 1.61 | 1.44 | 0.93 |
| `X86Avx2` | 2,048 | 1.60 | 1.51 | 0.88 | 0.83 |
| `X86Avx2` | 2,176 | 1.66 | 1.56 | 0.93 | 0.88 |
| `X86Avx2` | 2,177 | 1.71 | 1.61 | 0.96 | 0.90 |
| `X86Avx2` | 2,304 | 1.75 | 1.65 | 0.98 | 0.93 |
| `X86Sse2` | 2,048 | 1.57 | 1.46 | 0.78 | 0.71 |
| `X86Sse2` | 2,176 | 1.63 | 1.50 | 0.83 | 0.75 |
| `X86Sse2` | 2,177 | 1.67 | 1.55 | 0.85 | 0.77 |
| `X86Sse2` | 2,304 | 1.72 | 1.59 | 0.87 | 0.79 |

`Portable` beside it slows one chunk at a time more than the lanes on all three
paths. `X86Avx512` beside it does so on `X86Avx512` alone. There `X86Avx2` and
`X86Sse2` do better one chunk at a time, also just above their sizes. No size is
right for both neighbours on those two paths, so theirs are the sizes of a free
core. Other neighbours were not measured.

Against the source of the move, whose lanes take every message of more than one
chunk, a message of 1,025 bytes takes 0.46 to 0.64 of the time. In the default
build a message of 1,280 bytes on `X86Avx512` takes 0.75, and one of 2,176 bytes
0.89 on `X86Avx2` and 0.90 on `X86Sse2`. Those are best times. The medians of the
same runs, with other work on the machine, are 1.05, 1.22 and 1.17. One byte
longer the medians are 0.91, 0.94 and 0.93.

The next table has output of any length, read from a finished hasher in the
default build.

| Path | 64 bytes | 128 bytes | 256 bytes | 1 KiB | 64 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 91 (80 to 136) | 178 (144 to 324) | 160 (154 to 361) | 334 (273 to 706) | 17,935 (16,684 to 49,301) | 341,655 (272,828 to 826,699) |
| `X86Avx2` | 86 (79 to 138) | 187 (183 to 269) | 188 (174 to 242) | 423 (382 to 538) | 28,085 (24,398 to 62,290) | 468,045 (408,184 to 779,064) |
| `X86Sse2` | 82 (80 to 130) | 235 (190 to 1,201) | 183 (175 to 406) | 780 (698 to 1,371) | 46,112 (45,007 to 61,944) | 722,838 (704,960 to 1,773,412) |
| `Portable` | 126 (84 to 267) | 258 (212 to 331) | 380 (313 to 467) | 1,362 (1,255 to 2,151) | 106,917 (79,857 to 139,527) | 1,508,242 (1,280,525 to 2,117,999) |

### Batches

These are the times for 1 to 16 messages of one length, all together. A row
that names a path runs every group in its lanes. `hash_batch` chooses.

| Message | Path | 1 | 2 | 3 | 4 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 32 bytes | `X86Avx512` | 283 (257 to 398) | 384 (296 to 611) | 339 (268 to 594) | 274 (263 to 328) | 270 (247 to 413) | 419 (322 to 504) |
| 32 bytes | `X86Avx2` | 259 (230 to 546) | 275 (231 to 594) | 266 (240 to 521) | 197 (172 to 280) | 242 (186 to 339) | 634 (548 to 740) |
| 32 bytes | `X86Sse2` | 238 (217 to 466) | 273 (234 to 481) | 290 (229 to 330) | 206 (179 to 257) | 398 (310 to 627) | 1,054 (939 to 1,818) |
| 32 bytes | `Portable` | 105 (89 to 136) | 238 (188 to 281) | 322 (255 to 449) | 302 (246 to 439) | 611 (454 to 790) | 1,644 (1,308 to 2,208) |
| 32 bytes | `hash_batch` | 106 (88 to 160) | 231 (207 to 306) | 325 (250 to 397) | 235 (197 to 322) | 288 (225 to 358) | 434 (316 to 727) |
| 200 bytes | `X86Avx512` | 673 (643 to 739) | 1,452 (704 to 1,621) | 757 (661 to 1,407) | 509 (455 to 640) | 612 (572 to 716) | 807 (698 to 1,088) |
| 200 bytes | `X86Avx2` | 842 (742 to 1,952) | 1,020 (771 to 1,861) | 775 (747 to 870) | 617 (524 to 779) | 676 (591 to 900) | 1,748 (1,561 to 2,017) |
| 200 bytes | `X86Sse2` | 802 (715 to 816) | 837 (807 to 1,980) | 742 (724 to 1,897) | 575 (498 to 780) | 1,557 (1,125 to 3,802) | 3,107 (2,863 to 3,397) |
| 200 bytes | `Portable` | 374 (334 to 478) | 937 (846 to 1,157) | 1,180 (1,007 to 1,666) | 1,275 (956 to 1,731) | 3,031 (2,033 to 4,670) | 6,301 (5,310 to 8,573) |
| 200 bytes | `hash_batch` | 363 (328 to 515) | 896 (768 to 1,056) | 715 (653 to 1,036) | 493 (459 to 635) | 786 (688 to 867) | 846 (715 to 1,015) |
| 1,024 bytes | `X86Avx512` | 2,223 (2,180 to 3,411) | 2,388 (2,156 to 5,924) | 2,297 (2,175 to 4,777) | 1,699 (1,501 to 2,138) | 2,440 (2,283 to 3,446) | 2,431 (2,247 to 2,769) |
| 1,024 bytes | `X86Avx2` | 2,944 (2,805 to 7,175) | 3,761 (2,840 to 8,117) | 2,859 (2,802 to 3,338) | 2,242 (2,016 to 2,421) | 2,926 (2,856 to 7,237) | 5,802 (5,490 to 6,880) |
| 1,024 bytes | `X86Sse2` | 2,913 (2,675 to 4,497) | 3,745 (2,882 to 7,892) | 2,819 (2,688 to 3,635) | 2,331 (2,048 to 3,928) | 6,353 (5,628 to 8,323) | 11,818 (10,706 to 29,893) |
| 1,024 bytes | `Portable` | 1,656 (1,304 to 1,941) | 3,618 (3,245 to 3,882) | 4,960 (3,915 to 5,990) | 4,955 (4,199 to 6,913) | 13,384 (10,338 to 17,329) | 23,889 (20,681 to 33,617) |
| 1,024 bytes | `hash_batch` | 1,325 (1,266 to 1,969) | 2,287 (2,216 to 4,431) | 2,271 (2,172 to 3,535) | 1,712 (1,575 to 2,172) | 2,386 (2,201 to 2,973) | 2,392 (2,248 to 3,509) |
| 4,096 bytes | `X86Avx512` | 9,040 (8,800 to 21,160) | 9,358 (8,939 to 17,650) | 9,163 (8,831 to 10,976) | 7,335 (6,598 to 11,381) | 9,856 (9,410 to 16,460) | 9,437 (8,987 to 12,308) |
| 4,096 bytes | `X86Avx2` | 12,154 (11,553 to 31,076) | 11,749 (11,519 to 23,413) | 12,080 (11,596 to 16,665) | 9,398 (8,215 to 12,052) | 12,276 (11,523 to 22,488) | 24,273 (22,510 to 30,203) |
| 4,096 bytes | `X86Sse2` | 12,134 (11,098 to 23,822) | 12,078 (11,272 to 20,534) | 11,669 (11,260 to 29,564) | 9,078 (8,323 to 11,177) | 24,030 (22,419 to 36,175) | 48,673 (45,538 to 55,157) |
| 4,096 bytes | `Portable` | 7,759 (5,861 to 11,122) | 13,708 (11,307 to 19,646) | 19,762 (16,119 to 36,799) | 20,749 (16,874 to 25,465) | 51,160 (43,032 to 68,448) | 110,866 (85,543 to 134,254) |
| 4,096 bytes | `hash_batch` | 2,635 (2,106 to 3,478) | 4,288 (4,184 to 5,236) | 6,687 (6,237 to 8,736) | 6,551 (6,264 to 8,056) | 9,631 (9,286 to 17,297) | 9,595 (9,166 to 22,542) |

The same in the `native` build, medians alone.

| Message | Path | 1 | 2 | 3 | 4 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 32 bytes | `X86Avx512` | 260 | 215 | 223 | 305 | 280 | 364 |
| 32 bytes | `X86Avx2` | 205 | 150 | 164 | 225 | 254 | 510 |
| 32 bytes | `X86Sse2` | 203 | 162 | 179 | 211 | 391 | 798 |
| 32 bytes | `Portable` | 92 | 139 | 197 | 416 | 707 | 1,471 |
| 32 bytes | `hash_batch` | 97 | 137 | 215 | 286 | 301 | 312 |
| 200 bytes | `X86Avx512` | 707 | 512 | 579 | 725 | 712 | 716 |
| 200 bytes | `X86Avx2` | 573 | 447 | 400 | 597 | 675 | 1,238 |
| 200 bytes | `X86Sse2` | 581 | 417 | 407 | 588 | 1,208 | 2,316 |
| 200 bytes | `Portable` | 372 | 579 | 1,081 | 1,529 | 3,446 | 5,596 |
| 200 bytes | `hash_batch` | 384 | 820 | 714 | 670 | 719 | 739 |
| 1,024 bytes | `X86Avx512` | 2,280 | 1,789 | 2,313 | 2,260 | 2,343 | 2,331 |
| 1,024 bytes | `X86Avx2` | 2,065 | 1,680 | 2,114 | 2,076 | 2,144 | 4,418 |
| 1,024 bytes | `X86Sse2` | 2,081 | 1,481 | 2,129 | 2,086 | 4,148 | 8,326 |
| 1,024 bytes | `Portable` | 1,541 | 1,964 | 5,356 | 5,667 | 11,160 | 20,782 |
| 1,024 bytes | `hash_batch` | 1,318 | 1,698 | 2,354 | 2,278 | 2,267 | 2,284 |
| 4,096 bytes | `X86Avx512` | 9,277 | 7,122 | 9,477 | 9,249 | 9,540 | 9,685 |
| 4,096 bytes | `X86Avx2` | 8,681 | 6,458 | 8,791 | 8,642 | 8,778 | 18,354 |
| 4,096 bytes | `X86Sse2` | 8,612 | 6,667 | 8,575 | 8,602 | 17,665 | 34,701 |
| 4,096 bytes | `Portable` | 5,385 | 7,999 | 18,740 | 23,306 | 44,116 | 89,710 |
| 4,096 bytes | `hash_batch` | 1,680 | 3,348 | 6,422 | 8,325 | 9,435 | 9,695 |

A group of messages costs the lanes as much as its longest message, however few
there are. A message of more than one chunk also fills lanes alone. `hash_batch`
therefore takes the lanes when four times the cost of the messages alone is at
least `B` times the blocks of the longest and `G` more. The cost alone is the
number of blocks, or `M` for a message that is long enough for the lanes:

| Path | `B` | `G` | `M` |
| --- | --- | --- | --- |
| `X86Avx512` | 7 | 6 | 24 |
| `X86Avx2`, `X86Sse2` | 9 | 3 | 37 |
| The same with `avx512vl` | 6 | 4 | 28 |
| `Wasm32Simd128` | 9 | 4 | 37 |
| `Aarch64Neon` | 10 | 4 | 42 |

The rule was timed for 1 to 6 messages of one length, with 22 lengths from 32 to
4,096 bytes, in the three builds. The best times of the lanes and of one message
after the other were compared, and these are medians of five runs. The lanes it
picks take at most 6 percent longer, for two messages of 2,300 bytes on `X86Sse2`
in the `native` build. On `X86Avx512` they always gain. The lanes it leaves out
would save at most 13 percent, for two messages of 320 bytes on `X86Avx512` in the
default build. The runs differ there, from 14 percent down to 3.

### What each kernel gains

- `X86Avx512` is the fastest path from two chunks on in the default build. On
  long messages it is more than twice as fast as `X86Avx2` there.
- `X86Avx2` is about twice as fast as `X86Sse2` from eight chunks on.
- `X86Sse2` is about twice as fast as `Portable` on long messages.
- One compression at a time runs on the general registers on every path of
  x86-64. The vector paths use the rotation instruction of the processor there.
  `Portable` computes the same rounds in safe code.

The load of a block into a 512-bit vector is unsafe code. Built from eight
integers in safe code, it leaves the compiler short of registers in the rounds.
The kernel then takes about 8 percent longer on 64 KiB. The other vectors are
loaded in safe code, which the compiler turns into whole loads.

A single compression in vectors has no kernel on x86-64. On 64 bytes the
lower quartile of the general registers was 117 ns, and those of compressions
with AVX-512, AVX2, SSSE3 and SSE2 were 145, 175, 179 and 192 ns.

The rotation of that compression is inline assembly, which is unsafe code. In
safe code the compiler needs more registers for the rounds and keeps about 15
more words on the stack. One compression then has 953 instructions in place of
921, and long runs of blocks take 2 to 7 percent longer. `Portable` keeps the
safe form, because it is the reference for all other paths.

### WebAssembly

The kernel for `simd128` is safe code. These are medians in nanoseconds under
Node.js 27, with the least and the greatest of 25 batches in brackets. A caller
outside the repository timed them from JavaScript, startup excluded. It built
the module once without and once with `simd128`.

| Operation | No `simd128`, `Portable` | With `simd128`, `Portable` | With `simd128`, `Wasm32Simd128` |
| --- | --- | --- | --- |
| `hash`, 64 bytes | 72 (64 to 104) | 87 (69 to 115) | 138 (119 to 152) |
| `hash`, 1 KiB | 1,239 (1,030 to 1,485) | 1,512 (1,178 to 1,940) | 2,191 (1,800 to 3,705) |
| `hash`, 2 KiB | 2,960 (1,986 to 3,364) | 2,842 (2,271 to 4,077) | 4,314 (3,866 to 6,217) |
| `hash`, 3 KiB | 3,896 (3,074 to 5,621) | 5,564 (4,039 to 6,842) | 3,501 (3,321 to 3,957) |
| `hash`, 4 KiB | 5,227 (4,117 to 7,718) | 6,660 (5,634 to 8,589) | 3,610 (3,342 to 4,538) |
| `hash`, 16 KiB | 23,343 (17,347 to 27,775) | 27,718 (21,968 to 33,039) | 13,366 (13,192 to 21,391) |
| `hash`, 64 KiB | 92,545 (66,601 to 130,678) | 113,324 (64,000 to 126,832) | 52,414 (51,751 to 76,833) |
| `hash`, 1 MiB | 1,503,078 (1,175,203 to 1,861,163) | 1,667,283 (1,568,802 to 1,889,257) | 825,412 (818,397 to 1,062,126) |
| Output, 64 bytes | 96 (71 to 125) | 100 (94 to 122) | 147 (126 to 159) |
| Output, 1 KiB | 1,327 (1,102 to 1,640) | 1,350 (1,164 to 1,924) | 832 (803 to 1,637) |
| Output, 64 KiB | 79,623 (65,367 to 106,219) | 96,520 (75,742 to 113,465) | 53,127 (50,953 to 57,311) |
| 2 messages of 32 bytes | 160 (130 to 259) | 217 (130 to 272) | 357 (309 to 5,773) |
| 4 messages of 32 bytes | 332 (256 to 477) | 423 (300 to 455) | 375 (363 to 523) |
| 2 messages of 1,024 bytes | 2,451 (2,040 to 3,339) | 3,240 (2,702 to 3,935) | 3,264 (3,220 to 3,467) |
| 4 messages of 1,024 bytes | 4,872 (4,176 to 6,207) | 6,245 (4,754 to 8,798) | 3,292 (3,146 to 5,165) |
| 2 messages of 4,096 bytes | 12,815 (10,070 to 16,665) | 18,373 (12,190 to 24,521) | 13,102 (12,881 to 13,639) |
| 4 messages of 4,096 bytes | 22,836 (17,487 to 29,510) | 33,256 (24,271 to 43,344) | 13,715 (13,384 to 20,797) |

From 4 KiB on, `hash` with the kernel takes about half of the time of the portable
path. Two messages in lanes gain nothing, because half of the lanes are idle, and
`hash_batch` runs them one after the other.

### Against the source of the move

The source is the BLAKE3 module of PurRDF at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`. One program links both and times
them in 201 alternating pairs of batches, and in 1,001 for 16 MiB. This is the
median over the pairs of the time here divided by the time there, with the
quartiles in brackets, so less than one is faster here. The builds are release
for `x86-64`, release for `native`, and `x86-64` with fat link-time
optimization in one codegen unit. Each crate chooses its path, or runs the one
that the row names.

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| `hash` | 64 bytes | 0.48 (0.48 to 0.48) | 0.67 (0.65 to 0.70) | 0.48 (0.48 to 0.69) |
| `hash` | 1 KiB | 0.52 (0.49 to 0.66) | 0.82 (0.77 to 0.88) | 0.48 (0.48 to 0.49) |
| `hash` | 4 KiB | 1.00 (0.99 to 1.00) | 1.00 (0.99 to 1.00) | 0.99 (0.99 to 1.00) |
| `hash` | 64 KiB | 0.96 (0.95 to 0.96) | 0.96 (0.96 to 0.97) | 0.92 (0.91 to 0.92) |
| `hash` | 1 MiB | 0.98 (0.97 to 0.98) | 0.98 (0.96 to 0.99) | 0.96 (0.95 to 0.97) |
| `hash` | 16 MiB | 1.01 (0.92 to 1.10) | 0.94 (0.86 to 1.02) | 0.99 (0.91 to 1.09) |
| `keyed_hash` | 64 bytes | 0.52 (0.49 to 0.71) | 0.69 (0.66 to 0.74) | 0.50 (0.50 to 0.50) |
| `keyed_hash` | 1 KiB | 0.50 (0.49 to 0.61) | 0.78 (0.76 to 0.80) | 0.49 (0.48 to 0.49) |
| `keyed_hash` | 4 KiB | 1.00 (0.99 to 1.00) | 1.00 (0.99 to 1.00) | 0.99 (0.99 to 1.00) |
| `keyed_hash` | 64 KiB | 0.96 (0.96 to 0.97) | 0.96 (0.95 to 0.97) | 0.92 (0.91 to 0.92) |
| `keyed_hash` | 1 MiB | 0.98 (0.97 to 0.98) | 0.98 (0.96 to 0.99) | 0.96 (0.95 to 0.97) |
| `keyed_hash` | 16 MiB | 1.00 (0.89 to 1.15) | 0.95 (0.89 to 1.03) | 1.00 (0.94 to 1.06) |
| `Hasher`, parts of 8 KiB | 64 bytes | 0.99 (0.98 to 1.00) | 1.00 (0.98 to 1.01) | 1.02 (1.01 to 1.02) |
| `Hasher`, parts of 8 KiB | 1 KiB | 1.00 (0.98 to 1.02) | 1.02 (1.00 to 1.03) | 1.00 (0.98 to 1.04) |
| `Hasher`, parts of 8 KiB | 4 KiB | 1.01 (1.00 to 1.01) | 1.01 (1.00 to 1.01) | 1.01 (1.00 to 1.01) |
| `Hasher`, parts of 8 KiB | 64 KiB | 0.97 (0.96 to 0.98) | 0.99 (0.98 to 1.00) | 0.97 (0.97 to 0.98) |
| `Hasher`, parts of 8 KiB | 1 MiB | 0.99 (0.98 to 1.00) | 1.01 (1.00 to 1.01) | 0.99 (0.98 to 1.00) |
| `Hasher`, parts of 8 KiB | 16 MiB | 1.05 (0.98 to 1.11) | 1.01 (0.99 to 1.02) | 0.99 (0.97 to 1.01) |
| `RecordHasher` | 64 bytes | 1.02 (1.01 to 1.03) | 0.96 (0.94 to 0.98) | 0.87 (0.86 to 0.89) |
| `RecordHasher` | 1 KiB | 0.69 (0.61 to 0.85) | 0.78 (0.76 to 0.80) | 0.61 (0.60 to 0.72) |
| `RecordHasher` | 4 KiB | 1.01 (1.00 to 1.01) | 1.01 (1.01 to 1.01) | 1.00 (0.99 to 1.01) |
| `RecordHasher` | 64 KiB | 0.96 (0.96 to 0.97) | 0.97 (0.96 to 0.97) | 0.91 (0.91 to 0.92) |
| `RecordHasher` | 1 MiB | 0.98 (0.97 to 0.98) | 0.98 (0.97 to 1.00) | 0.95 (0.95 to 0.96) |
| `RecordHasher` | 16 MiB | 0.99 (0.86 to 1.12) | 0.92 (0.86 to 1.01) | 1.00 (0.92 to 1.09) |
| `hash_xof` of 3 bytes | 64 bytes | 0.97 (0.97 to 1.00) | 1.02 (1.00 to 1.05) | 1.00 (0.98 to 1.00) |
| `hash_xof` of 3 bytes | 1 KiB | 0.23 (0.21 to 0.23) | 0.18 (0.18 to 0.19) | 0.23 (0.23 to 0.23) |
| `hash_xof` of 3 bytes | 4 KiB | 0.23 (0.20 to 0.23) | 0.17 (0.17 to 0.18) | 0.22 (0.20 to 0.23) |
| `hash_xof` of 3 bytes | 64 KiB | 0.23 (0.22 to 0.23) | 0.18 (0.18 to 0.19) | 0.23 (0.22 to 0.23) |
| `hash_xof` of 3 bytes | 1 MiB | 0.23 (0.22 to 0.23) | 0.25 (0.23 to 0.28) | 0.23 (0.23 to 0.25) |
| `hash_xof` of 3 bytes | 16 MiB | 0.33 (0.29 to 0.34) | 0.27 (0.26 to 0.28) | 0.52 (0.44 to 0.61) |
| `X86Avx2` | 64 bytes | 0.52 (0.52 to 0.56) | 0.90 (0.89 to 0.91) | 0.53 (0.52 to 0.53) |
| `X86Avx2` | 1 KiB | 0.49 (0.49 to 0.66) | 0.77 (0.75 to 0.80) | 0.49 (0.48 to 0.52) |
| `X86Avx2` | 4 KiB | 0.93 (0.93 to 0.94) | 0.89 (0.88 to 0.90) | 0.93 (0.92 to 0.93) |
| `X86Avx2` | 64 KiB | 0.94 (0.94 to 0.94) | 0.98 (0.97 to 0.99) | 0.94 (0.94 to 0.95) |
| `X86Avx2` | 1 MiB | 0.95 (0.94 to 0.96) | 0.95 (0.95 to 0.96) | 0.93 (0.92 to 0.95) |
| `X86Avx2` | 16 MiB | 0.85 (0.81 to 0.92) | 1.03 (0.95 to 1.09) | 0.82 (0.72 to 0.92) |
| `X86Sse2` | 64 bytes | 0.57 (0.46 to 0.59) | 0.90 (0.87 to 0.92) | 0.41 (0.41 to 0.41) |
| `X86Sse2` | 1 KiB | 0.44 (0.43 to 0.59) | 0.76 (0.74 to 0.78) | 0.44 (0.43 to 0.57) |
| `X86Sse2` | 4 KiB | 0.93 (0.93 to 0.94) | 0.98 (0.97 to 0.99) | 0.93 (0.92 to 0.93) |
| `X86Sse2` | 64 KiB | 0.97 (0.96 to 0.97) | 0.99 (0.99 to 1.00) | 0.94 (0.93 to 0.96) |
| `X86Sse2` | 1 MiB | 0.97 (0.95 to 0.97) | 0.99 (0.98 to 1.00) | 0.95 (0.94 to 0.96) |
| `X86Sse2` | 16 MiB | 0.96 (0.95 to 0.97) | 0.98 (0.95 to 1.01) | 1.06 (1.03 to 1.11) |
| `Portable` | 64 bytes | 0.97 (0.93 to 1.00) | 0.99 (0.98 to 1.01) | 0.95 (0.95 to 0.95) |
| `Portable` | 1 KiB | 1.02 (1.00 to 1.03) | 1.07 (1.05 to 1.08) | 1.03 (1.01 to 1.04) |
| `Portable` | 4 KiB | 1.01 (0.99 to 1.02) | 1.06 (1.04 to 1.08) | 1.01 (0.99 to 1.03) |
| `Portable` | 64 KiB | 1.02 (1.02 to 1.03) | 1.06 (1.03 to 1.09) | 1.02 (1.00 to 1.03) |
| `Portable` | 1 MiB | 1.02 (1.02 to 1.03) | 1.05 (1.03 to 1.08) | 1.02 (1.00 to 1.03) |
| `Portable` | 16 MiB | 1.03 (0.97 to 1.08) | 1.05 (1.01 to 1.09) | 1.02 (0.97 to 1.08) |

A batch in the same three builds:

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| 1 message | 32 each | 0.31 (0.30 to 0.35) | 0.32 (0.31 to 0.35) | 0.30 (0.30 to 0.32) |
| 1 message | 64 each | 0.30 (0.30 to 0.31) | 0.33 (0.32 to 0.34) | 0.30 (0.30 to 0.31) |
| 1 message | 200 each | 0.49 (0.48 to 0.53) | 0.57 (0.55 to 0.60) | 0.48 (0.48 to 0.50) |
| 1 message | 1,024 each | 0.56 (0.56 to 0.56) | 0.69 (0.62 to 0.72) | 0.56 (0.56 to 0.72) |
| 1 message | 4,096 each | 0.22 (0.22 to 0.23) | 0.22 (0.22 to 0.22) | 0.22 (0.22 to 0.23) |
| 2 messages | 32 each | 0.63 (0.57 to 0.70) | 0.60 (0.57 to 0.62) | 0.56 (0.56 to 0.63) |
| 2 messages | 64 each | 0.56 (0.55 to 0.59) | 0.60 (0.58 to 0.63) | 0.64 (0.63 to 0.66) |
| 2 messages | 200 each | 0.94 (0.93 to 1.06) | 1.07 (0.97 to 1.12) | 0.94 (0.93 to 1.03) |
| 2 messages | 1,024 each | 0.95 (0.95 to 0.96) | 0.97 (0.96 to 0.98) | 0.96 (0.96 to 0.97) |
| 2 messages | 4,096 each | 0.44 (0.44 to 0.45) | 0.43 (0.43 to 0.43) | 0.44 (0.44 to 0.45) |
| 4 messages | 32 each | 1.00 (0.97 to 1.01) | 0.86 (0.83 to 0.88) | 0.93 (0.92 to 0.95) |
| 4 messages | 64 each | 1.01 (1.00 to 1.02) | 0.87 (0.85 to 0.88) | 0.95 (0.94 to 0.95) |
| 4 messages | 200 each | 0.98 (0.97 to 0.99) | 0.94 (0.92 to 0.96) | 0.96 (0.94 to 0.98) |
| 4 messages | 1,024 each | 0.96 (0.96 to 0.96) | 0.96 (0.94 to 0.97) | 0.95 (0.95 to 0.96) |
| 4 messages | 4,096 each | 0.88 (0.87 to 0.88) | 0.85 (0.84 to 0.86) | 0.88 (0.88 to 0.88) |
| 8 messages | 32 each | 0.87 (0.85 to 0.88) | 0.86 (0.84 to 0.88) | 0.94 (0.94 to 0.95) |
| 8 messages | 64 each | 0.87 (0.86 to 0.88) | 0.87 (0.84 to 0.88) | 0.95 (0.93 to 0.96) |
| 8 messages | 200 each | 0.93 (0.92 to 0.94) | 0.94 (0.92 to 0.95) | 0.95 (0.93 to 0.96) |
| 8 messages | 1,024 each | 0.94 (0.93 to 0.94) | 0.95 (0.94 to 0.96) | 0.94 (0.94 to 0.95) |
| 8 messages | 4,096 each | 0.93 (0.93 to 0.94) | 0.94 (0.93 to 0.95) | 0.94 (0.93 to 0.95) |
| 16 messages | 32 each | 0.90 (0.88 to 0.91) | 0.84 (0.81 to 0.86) | 0.93 (0.91 to 0.94) |
| 16 messages | 64 each | 0.91 (0.89 to 0.92) | 0.84 (0.81 to 0.86) | 0.93 (0.90 to 0.95) |
| 16 messages | 200 each | 0.94 (0.91 to 0.95) | 0.93 (0.90 to 0.95) | 0.94 (0.94 to 0.96) |
| 16 messages | 1,024 each | 0.93 (0.93 to 0.94) | 0.93 (0.91 to 0.94) | 0.94 (0.93 to 0.95) |
| 16 messages | 4,096 each | 0.93 (0.92 to 0.95) | 0.92 (0.91 to 0.94) | 0.93 (0.93 to 0.94) |
| 64 messages | 32 each | 0.88 (0.87 to 0.90) | 0.84 (0.83 to 0.86) | 0.92 (0.89 to 0.94) |
| 64 messages | 64 each | 0.89 (0.88 to 0.90) | 0.85 (0.83 to 0.87) | 0.94 (0.93 to 0.95) |
| 64 messages | 200 each | 0.91 (0.90 to 0.94) | 0.93 (0.90 to 0.95) | 0.95 (0.94 to 0.96) |
| 64 messages | 1,024 each | 0.93 (0.93 to 0.94) | 0.93 (0.92 to 0.94) | 0.93 (0.93 to 0.95) |
| 64 messages | 4,096 each | 0.93 (0.92 to 0.93) | 0.92 (0.91 to 0.94) | 0.93 (0.92 to 0.93) |

Short messages, timed by a smaller program in 401 pairs:

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| `hash` | 0 | 0.53 (0.52 to 0.61) | 0.73 (0.62 to 0.78) | 0.64 (0.57 to 0.78) |
| `hash` | 1 | 0.48 (0.47 to 0.63) | 0.73 (0.64 to 0.79) | 0.49 (0.48 to 0.54) |
| `hash` | 16 | 0.56 (0.54 to 0.71) | 0.75 (0.68 to 0.79) | 0.59 (0.57 to 0.63) |
| `hash` | 31 | 0.52 (0.47 to 0.66) | 0.76 (0.72 to 0.81) | 0.62 (0.51 to 0.67) |
| `hash` | 40 | 0.53 (0.48 to 0.66) | 0.72 (0.63 to 0.78) | 0.52 (0.48 to 0.66) |
| `hash` | 63 | 0.51 (0.48 to 0.55) | 0.63 (0.57 to 0.74) | 0.49 (0.48 to 0.51) |
| `hash` | 64 | 0.55 (0.50 to 0.68) | 0.75 (0.60 to 0.79) | 0.57 (0.53 to 0.60) |
| `hash` | 65 | 0.71 (0.58 to 0.76) | 0.84 (0.79 to 0.88) | 0.72 (0.53 to 0.76) |
| `hash` | 200 | 0.62 (0.54 to 0.71) | 0.79 (0.74 to 0.80) | 0.69 (0.52 to 0.74) |
| `RecordHasher` | 0 | 0.97 (0.96 to 1.00) | 1.00 (0.97 to 1.10) | 0.88 (0.83 to 0.92) |
| `RecordHasher` | 1 | 0.96 (0.94 to 0.98) | 0.98 (0.96 to 1.01) | 0.92 (0.89 to 0.94) |
| `RecordHasher` | 16 | 0.99 (0.97 to 1.02) | 0.98 (0.94 to 1.02) | 0.91 (0.89 to 0.93) |
| `RecordHasher` | 31 | 1.00 (0.96 to 1.03) | 0.96 (0.93 to 0.98) | 0.92 (0.87 to 0.95) |
| `RecordHasher` | 40 | 1.00 (0.96 to 1.03) | 0.96 (0.94 to 1.00) | 0.93 (0.91 to 0.95) |
| `RecordHasher` | 63 | 1.00 (0.96 to 1.02) | 0.93 (0.90 to 0.98) | 0.91 (0.88 to 0.93) |
| `RecordHasher` | 64 | 1.00 (0.98 to 1.02) | 0.98 (0.95 to 1.01) | 0.90 (0.86 to 0.94) |
| `RecordHasher` | 65 | 1.00 (0.97 to 1.04) | 0.99 (0.97 to 1.02) | 0.95 (0.92 to 0.96) |
| `RecordHasher` | 200 | 1.00 (0.96 to 1.05) | 1.01 (0.98 to 1.04) | 0.98 (0.95 to 0.99) |
| `Portable` | 0 | 1.00 (0.98 to 1.01) | 1.06 (1.01 to 1.10) | 1.00 (0.97 to 1.03) |
| `Portable` | 1 | 0.98 (0.96 to 1.00) | 1.04 (1.01 to 1.07) | 0.98 (0.96 to 1.02) |
| `Portable` | 16 | 1.01 (0.98 to 1.03) | 1.02 (1.00 to 1.04) | 1.00 (0.98 to 1.02) |
| `Portable` | 31 | 1.00 (0.98 to 1.03) | 1.05 (1.03 to 1.08) | 1.00 (0.98 to 1.02) |
| `Portable` | 40 | 1.01 (0.99 to 1.04) | 1.02 (0.99 to 1.05) | 1.03 (1.01 to 1.05) |
| `Portable` | 63 | 1.02 (0.97 to 1.07) | 1.03 (1.00 to 1.07) | 1.01 (0.99 to 1.03) |
| `Portable` | 64 | 0.99 (0.96 to 1.03) | 1.01 (0.98 to 1.04) | 0.99 (0.96 to 1.01) |
| `Portable` | 65 | 1.02 (0.99 to 1.05) | 1.09 (1.06 to 1.12) | 1.02 (1.00 to 1.05) |
| `Portable` | 200 | 1.03 (0.99 to 1.07) | 1.06 (1.02 to 1.10) | 1.01 (0.99 to 1.04) |
| `hash_xof` of 3 bytes | 32 | 0.88 (0.85 to 0.91) | 0.85 (0.83 to 0.87) | 0.89 (0.86 to 0.93) |

Streams on a named path, in 201 pairs. Each makes a hasher, updates it once and
takes the digest:

| Path | Mode | Bytes | `Hasher`, `x86-64` | `Hasher`, `native` | `Hasher`, fat LTO | `RecordHasher`, `x86-64` | `RecordHasher`, `native` | `RecordHasher`, fat LTO |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | Hash | 64 | 0.77 (0.77 to 0.78) | 0.76 (0.76 to 0.77) | 0.86 (0.81 to 0.94) | 0.66 (0.65 to 0.91) | 0.66 (0.66 to 0.67) | 0.80 (0.74 to 0.83) |
| `X86Avx512` | Hash | 4,096 | 0.99 (0.98 to 1.00) | 0.98 (0.97 to 0.98) | 0.99 (0.98 to 1.00) | 0.98 (0.98 to 1.00) | 0.98 (0.98 to 1.00) | 0.99 (0.98 to 0.99) |
| `X86Avx512` | Keyed | 64 | 0.96 (0.94 to 0.98) | 0.88 (0.78 to 0.94) | 0.88 (0.86 to 0.91) | 0.69 (0.68 to 0.69) | 0.68 (0.68 to 0.69) | 0.88 (0.84 to 0.93) |
| `X86Avx512` | Keyed | 4,096 | 0.99 (0.99 to 1.02) | 0.99 (0.98 to 1.00) | 1.01 (1.01 to 1.02) | 0.98 (0.98 to 1.00) | 0.98 (0.98 to 0.99) | 1.00 (1.00 to 1.01) |
| `X86Avx512` | Derivation | 64 | 0.85 (0.71 to 0.90) | 0.80 (0.69 to 0.82) | 0.71 (0.69 to 0.88) | 0.61 (0.61 to 0.61) | 0.62 (0.62 to 0.64) | 0.88 (0.85 to 0.92) |
| `X86Avx512` | Derivation | 4,096 | 0.97 (0.96 to 1.00) | 0.96 (0.96 to 0.97) | 1.00 (1.00 to 1.01) | 0.96 (0.95 to 1.00) | 0.95 (0.95 to 0.96) | 1.00 (0.99 to 1.00) |
| `X86Avx2` | Hash | 64 | 0.70 (0.69 to 0.73) | 0.76 (0.76 to 0.76) | 0.78 (0.75 to 0.80) | 0.56 (0.55 to 0.75) | 0.78 (0.67 to 0.80) | 0.72 (0.70 to 0.73) |
| `X86Avx2` | Hash | 4,096 | 0.93 (0.92 to 0.94) | 0.92 (0.90 to 0.92) | 0.92 (0.91 to 0.92) | 0.92 (0.91 to 0.93) | 0.91 (0.90 to 0.91) | 0.92 (0.92 to 0.92) |
| `X86Avx2` | Keyed | 64 | 0.70 (0.69 to 0.74) | 0.77 (0.77 to 0.78) | 0.82 (0.80 to 0.85) | 0.58 (0.58 to 0.58) | 0.80 (0.68 to 0.86) | 0.78 (0.77 to 0.80) |
| `X86Avx2` | Keyed | 4,096 | 0.94 (0.93 to 0.95) | 0.92 (0.91 to 0.93) | 0.93 (0.93 to 0.94) | 0.94 (0.93 to 0.94) | 0.91 (0.90 to 0.91) | 0.92 (0.92 to 0.93) |
| `X86Avx2` | Derivation | 64 | 0.61 (0.61 to 0.63) | 0.82 (0.80 to 0.84) | 0.80 (0.78 to 0.82) | 0.51 (0.50 to 0.52) | 0.62 (0.62 to 0.78) | 0.73 (0.70 to 0.75) |
| `X86Avx2` | Derivation | 4,096 | 0.93 (0.93 to 0.93) | 0.91 (0.90 to 0.92) | 0.92 (0.92 to 0.93) | 0.86 (0.85 to 0.86) | 0.89 (0.88 to 0.89) | 0.92 (0.91 to 0.92) |
| `X86Sse2` | Hash | 64 | 0.66 (0.65 to 0.67) | 0.74 (0.73 to 0.87) | 0.73 (0.71 to 0.75) | 0.52 (0.51 to 0.57) | 0.63 (0.62 to 0.67) | 0.67 (0.66 to 0.68) |
| `X86Sse2` | Hash | 4,096 | 0.94 (0.94 to 0.95) | 0.98 (0.98 to 0.99) | 0.92 (0.91 to 0.93) | 0.94 (0.94 to 0.95) | 0.98 (0.98 to 0.99) | 0.92 (0.91 to 0.93) |
| `X86Sse2` | Keyed | 64 | 0.67 (0.66 to 0.69) | 0.76 (0.75 to 0.89) | 0.77 (0.75 to 0.79) | 0.68 (0.58 to 0.71) | 0.63 (0.63 to 0.86) | 0.83 (0.83 to 0.84) |
| `X86Sse2` | Keyed | 4,096 | 0.95 (0.94 to 0.96) | 1.00 (0.99 to 1.00) | 0.94 (0.93 to 0.95) | 0.94 (0.94 to 0.95) | 0.98 (0.98 to 0.98) | 0.93 (0.92 to 0.94) |
| `X86Sse2` | Derivation | 64 | 0.57 (0.57 to 0.58) | 0.66 (0.65 to 0.66) | 0.76 (0.74 to 0.78) | 0.48 (0.48 to 0.48) | 0.60 (0.60 to 0.77) | 0.75 (0.69 to 0.81) |
| `X86Sse2` | Derivation | 4,096 | 0.93 (0.92 to 0.93) | 0.97 (0.97 to 0.99) | 0.93 (0.92 to 0.93) | 0.92 (0.92 to 0.93) | 0.96 (0.95 to 0.98) | 0.92 (0.91 to 0.93) |
| `Portable` | Hash | 64 | 0.99 (0.98 to 0.99) | 1.00 (1.00 to 1.01) | 0.88 (0.86 to 0.90) | 1.00 (0.99 to 1.00) | 1.03 (1.02 to 1.05) | 0.86 (0.85 to 0.87) |
| `Portable` | Hash | 4,096 | 1.02 (0.96 to 1.03) | 1.06 (1.04 to 1.09) | 1.00 (0.97 to 1.03) | 1.02 (1.01 to 1.04) | 1.06 (1.04 to 1.08) | 0.99 (0.98 to 1.00) |
| `Portable` | Keyed | 64 | 1.02 (1.01 to 1.05) | 1.02 (1.01 to 1.04) | 0.94 (0.92 to 0.97) | 1.05 (1.05 to 1.06) | 1.09 (1.09 to 1.10) | 0.97 (0.95 to 0.98) |
| `Portable` | Keyed | 4,096 | 1.03 (1.02 to 1.03) | 1.06 (1.03 to 1.10) | 1.00 (0.99 to 1.02) | 1.02 (0.99 to 1.04) | 1.04 (1.03 to 1.08) | 1.01 (0.98 to 1.02) |
| `Portable` | Derivation | 64 | 1.01 (1.00 to 1.02) | 1.00 (1.00 to 1.02) | 0.97 (0.95 to 1.00) | 1.02 (1.00 to 1.05) | 1.08 (1.07 to 1.10) | 1.02 (1.00 to 1.05) |
| `Portable` | Derivation | 4,096 | 1.03 (1.01 to 1.04) | 1.06 (1.04 to 1.09) | 1.01 (0.98 to 1.05) | 1.02 (1.00 to 1.04) | 1.05 (1.04 to 1.07) | 1.01 (0.99 to 1.03) |

Most rows are as fast as the source or faster. `hash` of 2, 3, 5, 8 and 16 KiB
and of 100,000 bytes takes 4 to 12 percent less. Output from 1 KiB on takes about
a fifth of the time, because its blocks run side by side. These rows are slower
beyond the spread:

- `Portable` takes 5 to 7 percent longer in the `native` build from 1 KiB on, 9
  percent at 65 bytes, 6 at 200 bytes and 1 to 6 below that. A hasher on that
  path takes up to 9 percent longer there, the most for a `RecordHasher` under a
  key with 64 bytes. In the other builds the rows are 0 to 3 percent longer, and
  5 for that `RecordHasher` in the default build. The source rotates in inline
  assembly on its portable path, and here that path is safe code. A trial with the
  instruction in its place removed the loss in the default build and only part of
  it in the `native` build. The rest there is not explained. A hypothesis is the
  barrier that keeps the compiler from using vectors, which sends four words
  through memory in each compression.
- `Hasher` and `RecordHasher` take 1 to 2 percent longer in some builds at 64
  bytes, 1 KiB and 4 KiB, and a batch of 4 messages of 64 bytes 1 percent in the
  default build.

A copy of 18 KiB costs about as much as the hash of a short message, so no
constructor makes one. In each of the three builds the compiler writes the hasher
once, where the caller keeps it. A `Hasher` on `Portable` for 64 bytes then runs
1,697 instructions in the default build against 1,676 for the source, and 1,697
against 1,807 with fat link-time optimization.

The time of a long message also moves from one run of a program to the next. In
one run of the default build `hash` of 64 KiB took 1.08 of the time of the source,
and in nine others 0.92 to 0.96. The cause is not known. A hypothesis is where the
system places the memory. The tables for the default and the fat build have a
second run, because the first had such rows.

Fewer instructions are not always less time. On 4 KiB, `hash` runs 21 to 23
percent more instructions than the source, and `Hasher` and `RecordHasher` 10 to
12 percent more, in about the same number of cycles. For `hash` in the default
build that is 7,724 against 6,377 instructions and 6,433 against 6,400 cycles. Up
to 1 KiB the difference is greater, because the source hashes one chunk with an
AVX2 kernel: 15,252 against 7,438 instructions for 1 KiB, in 5,704 against 7,711
cycles. On 64 KiB `hash` runs 1 to 2 percent fewer.

The rows for 16 MiB do not fit the cache, and move with the use of memory by
other work.

### 64-bit Arm

These are medians in nanoseconds for one call, with the 95 percent interval that
the benchmark prints in brackets.

| Path | 64 bytes | 1,025 bytes | 2 KiB | 2,560 bytes | 2,752 bytes | 3 KiB |
| --- | --- | --- | --- | --- | --- | --- |
| `Aarch64Neon` | 85.6 (85.6 to 85.6) | 1,460 (1,459 to 1,460) | 2,645 (2,645 to 2,646) | 3,372 (3,371 to 3,372) | 3,456 (3,455 to 3,457) | 3,461 (3,460 to 3,462) |
| `Portable` | 85.4 (85.4 to 85.4) | 1,456 (1,456 to 1,456) | 2,643 (2,643 to 2,643) | 3,368 (3,367 to 3,369) | 3,604 (3,603 to 3,605) | 3,998 (3,997 to 3,999) |

| Path | 4 KiB | 5 KiB | 8 KiB | 16 KiB | 64 KiB | 1 MiB | 16 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `Aarch64Neon` | 3,407 (3,406 to 3,407) | 4,826 (4,826 to 4,827) | 6,737 (6,736 to 6,739) | 13,380 (13,380 to 13,380) | 53,270 (53,260 to 53,290) | 857,100 (856,700 to 857,300) | 13,700,000 (13,690,000 to 13,700,000) |
| `Portable` | 5,356 (5,355 to 5,357) | 6,699 (6,698 to 6,699) | 10,760 (10,760 to 10,760) | 21,610 (21,610 to 21,610) | 86,700 (86,690 to 86,720) | 1,390,000 (1,390,000 to 1,391,000) | 22,230,000 (22,230,000 to 22,240,000) |

The four lanes take 87 percent of the time of `Portable` at 3 KiB, 64 at 4 KiB,
72 at 5 KiB and 61 to 63 from 8 KiB on. Up to 2,688 bytes both paths run the same
code. Output runs in lanes from three blocks on:

| Path | 128 bytes | 192 bytes | 256 bytes | 1 KiB | 64 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `Aarch64Neon` | 162.4 (162.3 to 162.5) | 185.2 (185.1 to 185.2) | 187.6 (187.6 to 187.7) | 750.2 (749.9 to 750.3) | 47,960 (47,950 to 47,970) | 769,000 (768,800 to 769,300) |
| `Portable` | 162.1 (162.0 to 162.1) | 241.6 (241.6 to 241.7) | 321.1 (321.0 to 321.2) | 1,274 (1,274 to 1,275) | 81,370 (81,350 to 81,380) | 1,304,000 (1,303,000 to 1,304,000) |

These are batches, where `hash_batch` chooses between the lanes and one message
after the other:

| Message | Path | 1 | 2 | 3 | 4 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 32 bytes | `hash_batch` | 92.6 (92.5 to 92.6) | 175.7 (175.7 to 175.8) | 258.3 (258.1 to 258.5) | 278.3 (278.3 to 278.4) | 548.9 (548.8 to 548.9) | 1,094 (1,094 to 1,094) |
| 32 bytes | `Portable` | 90.0 (90.0 to 90.0) | 174.0 (173.9 to 174.0) | 257.6 (257.6 to 257.7) | 342.0 (341.9 to 342.1) | 676.9 (676.6 to 677.2) | 1,353 (1,352 to 1,353) |
| 200 bytes | `hash_batch` | 342.0 (342.0 to 342.1) | 672.2 (672.2 to 672.3) | 857.8 (857.8 to 858.0) | 864.8 (864.7 to 865.0) | 1,723 (1,722 to 1,724) | 3,444 (3,443 to 3,445) |
| 200 bytes | `Portable` | 339.9 (339.8 to 340.0) | 670.4 (670.4 to 670.5) | 1,001 (1,000 to 1,001) | 1,330 (1,329 to 1,330) | 2,654 (2,654 to 2,655) | 5,290 (5,289 to 5,290) |
| 1,024 bytes | `hash_batch` | 1,289 (1,288 to 1,289) | 2,564 (2,563 to 2,564) | 3,223 (3,223 to 3,224) | 3,230 (3,230 to 3,231) | 6,453 (6,452 to 6,454) | 12,910 (12,900 to 12,910) |
| 1,024 bytes | `Portable` | 1,287 (1,287 to 1,288) | 2,562 (2,561 to 2,563) | 3,835 (3,834 to 3,836) | 5,108 (5,107 to 5,109) | 10,210 (10,200 to 10,210) | 20,390 (20,390 to 20,400) |
| 4,096 bytes | `hash_batch` | 3,420 (3,419 to 3,420) | 6,824 (6,823 to 6,825) | 10,230 (10,230 to 10,230) | 13,400 (13,400 to 13,400) | 26,800 (26,790 to 26,800) | 53,590 (53,580 to 53,600) |
| 4,096 bytes | `Portable` | 5,350 (5,350 to 5,351) | 10,700 (10,700 to 10,700) | 16,040 (16,040 to 16,040) | 21,380 (21,370 to 21,380) | 42,740 (42,730 to 42,750) | 85,470 (85,470 to 85,500) |

These make a hasher, update it once and take the digest:

| Operation | 64 bytes | 4 KiB |
| --- | --- | --- |
| `Hasher` | 202.0 (200.0 to 203.5) | 3,574 (3,572 to 3,576) |
| `RecordHasher` | 112.4 (112.3 to 112.4) | 3,439 (3,438 to 3,440) |
| `Hasher` on `Aarch64Neon` | 188.8 (188.7 to 188.9) | 3,569 (3,565 to 3,571) |
| `Hasher` on `Portable` | 190.6 (188.7 to 193.0) | 5,513 (5,512 to 5,515) |

At 3 KiB a `RecordHasher` takes 4,045 ns and a `Hasher` 3,611, because the
smaller buffer takes the message one chunk at a time.

The sizes at which the lanes start come from an older run. The lanes took every
group there, however short:

| Four lanes against `Portable` | Lanes | `Portable` |
| --- | --- | --- |
| Message of 1,025 bytes | 3,333 (3,333 to 3,334) | 1,451 (1,451 to 1,452) |
| Message of 2 KiB | 3,337 (3,337 to 3,338) | 2,635 (2,634 to 2,635) |
| Output of 128 bytes | 182.1 (182.1 to 182.2) | 162.4 (162.4 to 162.5) |
| Output of 256 bytes | 187.2 (187.1 to 187.3) | 321.8 (321.7 to 321.8) |
| Output of 64 KiB | 47,800 (47,800 to 47,810) | 81,540 (81,530 to 81,560) |
| 2 messages of 200 bytes | 845.5 (845.4 to 845.6) | 666.0 (666.0 to 666.1) |
| 3 messages of 200 bytes | 851.4 (851.3 to 851.5) | 995.4 (995.3 to 995.6) |
| 3 messages of 1 KiB | 3,218 (3,217 to 3,219) | 3,819 (3,819 to 3,820) |
| 3 messages of 32 bytes | 262.6 (262.6 to 262.7) | 254.5 (254.4 to 254.5) |
| 4 messages of 32 bytes | 268.1 (268.1 to 268.1) | 337.7 (337.6 to 337.8) |
| 4 messages of 4 KiB | 13,400 (13,390 to 13,400) | 21,300 (21,300 to 21,300) |

In the same run one compression whose four quarter rounds share a NEON vector took
more than twice the time of `Portable`, so the crate has no such kernel:

| Bytes | One block in a vector | `Portable` |
| --- | --- | --- |
| 64 | 198.2 (198.2 to 198.4) | 84.0 (83.9 to 84.0) |
| 256 | 747.5 (747.3 to 747.7) | 332.7 (332.7 to 332.8) |
| 1,024 | 2,931 (2,931 to 2,932) | 1,281 (1,281 to 1,282) |

The machine is a hosted CI runner of the type `ubuntu-24.04-arm` with the image
`ubuntu24-arm64/20261213.212`, on one thread with rustc 1.103.0-nightly
(6f5af70d5) and the default build target. The log does not name the processor.
The last two tables are from the older run. All other figures of this section are
from one run of the Arm code that the crate has now. The CI job `NEON kernels`
compares the paths and times them again on every change.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3 and
rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the machine busy
during the runs, with a load of 20 to 48 on 32 hardware threads, and of about 70
in the runs with a neighbour on the core. That widens the spread and moves single
rows. Compare the rows of one build with each other, not one build with the next.
Repeat the measurement with the command below.

```sh
make bench CRATE=thin-rust-blake3
```

The benchmark uses `thin-rust-testkit`. It warms up for 100 ms and then times 25
batches of calls. It covers each path that the machine can run.

## Minimum memory

- The direct reader occupies 128 bytes on the x86-64 build above. The
  buffered reader occupies 200, including a 64-byte block and its number.
  `CurrentThreadWindow` records no allocations for a prepared context,
  a stream of 4,096 bytes, 80 single-byte reads, a seek and a 2 KiB read.
- A `RecordHasher` is about 3 KiB and a `Hasher` about 18 KiB. Both hold 54
  chaining values, enough for a message of any length.
- The kernels keep their lanes on the stack. AVX-512 needs the most, about
  10 KiB for a long message.
- Build without the `std` feature for a target that has the features of one
  path. The run-time detection is then left out.
- WebAssembly without `simd128` contains the portable path alone.

## Trade-offs

- Every path gives the same bytes. Name one with `Blake3Backend` only to compare
  or time it: a named path does not follow the processor.
- The order of the paths and the rule for batches come from the measurements on
  the machine above. Another processor with the same features can rank them
  differently.
- Keyed hashing and key derivation overwrite what they hold on drop. That costs a
  hasher a few nanoseconds and the time to fill the bytes it has buffered.
  The buffered reader also wipes saved output before replacing it.
  Hashing without a key holds no secret of the crate and overwrites nothing.
- The buffer of a `Hasher` starts on a cache line, so the type has an alignment
  of 64 bytes.
- `Portable` is safe code and a few percent slower than the compression with the
  rotation instruction.
- `hash_with_join` calls your workers once for each cut. A least piece that is
  too short spends the gain on scheduling.
- The hardware paths add calls into functions compiled for a processor feature,
  each behind a check, the load of a 512-bit vector and the rotation instruction.
  All unsafe code is in `src/kernel.rs`.
