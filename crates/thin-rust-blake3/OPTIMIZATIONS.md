<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-blake3`

BLAKE3 cuts a message into chunks of 1,024 bytes and joins them in a binary
tree. A chunk is hashed block by block, 64 bytes at a time. Different chunks do
not wait for each other, so several run side by side in the lanes of a vector.
See the [README](README.md) for the items.

## Automatic

- From two chunks on, chunks run side by side: sixteen with AVX-512, eight with
  AVX2, four with SSE2 or NEON. The standard library detects the features once,
  and each later call reads its stored answer.
- A tree of two to four chunks fills few lanes. AVX-512 then holds each chunk in
  a quarter of its vectors, and AVX2 uses 128-bit vectors.
- A single compression runs on the general registers of x86-64 and of
  WebAssembly. No vector form was faster there.
- Whole subtrees are read where they lie. A hasher copies only what is left
  after the last one.
- Output of two blocks or more is computed side by side.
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
- Keep a `DeriveKeyContext` for many keys in one context.
- Implement `Join` with your own workers and pass it to `hash_with_join` for a
  message of several hundred KiB or more. A least piece of 256 KiB keeps every
  piece as long as AVX-512 takes at once.
- Without the `std` feature, state the processor features in the build target,
  such as `-C target-feature=+avx512f,+avx2`. The levels `x86-64-v3` and
  `x86-64-v4` include those of AVX2 and AVX-512.
- Build for WebAssembly with `-C target-feature=+simd128`.

## Maximum throughput

These are medians in nanoseconds for one call, with the least and the greatest
of 25 batches in brackets. The build is release for the default `x86-64`
target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Operation | 64 bytes | 1 KiB | 2 KiB | 4 KiB | 16 KiB | 64 KiB | 1 MiB | 16 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 73 (58 to 81) | 1,274 (970 to 1,374) | 1,513 (1,424 to 1,700) | 2,112 (2,078 to 2,214) | 2,567 (2,544 to 3,285) | 9,229 (9,127 to 9,333) | 160,764 (145,821 to 165,414) | 5,178,884 (4,144,705 to 5,813,665) |
| `X86Avx2` | 78 (68 to 89) | 1,262 (1,036 to 1,315) | 2,131 (2,001 to 2,614) | 3,046 (2,981 to 3,080) | 6,066 (5,971 to 6,516) | 22,996 (22,700 to 23,744) | 381,074 (373,638 to 386,753) | 10,046,087 (7,254,641 to 12,756,455) |
| `X86Sse2` | 83 (61 to 94) | 1,228 (1,138 to 1,716) | 2,046 (2,010 to 2,292) | 3,088 (2,951 to 3,236) | 11,733 (11,468 to 11,991) | 46,367 (45,660 to 47,229) | 755,610 (739,674 to 762,746) | 13,064,956 (12,084,135 to 13,804,574) |
| `Portable` | 82 (70 to 92) | 1,217 (1,141 to 1,326) | 3,168 (2,720 to 3,582) | 7,052 (5,436 to 8,345) | 25,216 (21,781 to 33,888) | 114,786 (87,964 to 148,771) | 1,961,483 (1,463,883 to 2,054,728) | 31,479,250 (27,037,175 to 37,647,454) |
| `hash` | 88 (76 to 102) | 1,239 (1,147 to 1,444) | 2,003 (1,549 to 2,029) | 2,138 (2,099 to 2,156) | 2,560 (2,543 to 2,589) | 9,236 (9,067 to 9,333) | 163,451 (154,521 to 168,762) | 6,072,707 (4,097,306 to 27,793,312) |
| `keyed_hash` | 85 (74 to 102) | 1,327 (1,109 to 1,550) | 2,020 (1,988 to 2,815) | 2,137 (2,102 to 2,228) | 2,564 (2,547 to 2,590) | 9,232 (9,171 to 9,356) | 155,945 (152,546 to 166,560) | 7,910,441 (6,391,967 to 8,570,421) |
| `Hasher`, one `update` | 193 (151 to 260) | 1,460 (1,347 to 1,669) | 2,223 (2,156 to 2,316) | 2,371 (2,340 to 2,683) | 2,777 (2,670 to 2,883) | 9,387 (9,270 to 10,849) | 156,335 (148,544 to 162,393) | 7,719,467 (5,764,676 to 8,764,216) |
| `RecordHasher`, one `update` | 116 (102 to 165) | 1,370 (1,259 to 1,589) | 2,082 (2,057 to 2,145) | 2,199 (2,147 to 2,254) | 2,627 (2,596 to 2,667) | 9,333 (9,148 to 14,837) | 163,397 (149,354 to 166,860) | 6,979,250 (4,437,006 to 8,541,543) |

A build for a newer processor changes the code of each path. These are the
medians of a build for the processor of the machine, `target-cpu=native`.

| Path | 64 bytes | 1 KiB | 2 KiB | 4 KiB | 16 KiB | 64 KiB | 1 MiB | 16 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 110 | 1,617 | 2,019 | 2,149 | 2,737 | 9,714 | 160,012 | 4,782,518 |
| `X86Avx2` | 103 | 1,754 | 2,230 | 2,361 | 4,705 | 17,595 | 284,954 | 7,533,077 |
| `X86Sse2` | 105 | 1,778 | 2,229 | 2,355 | 8,857 | 33,945 | 548,840 | 9,622,584 |
| `Portable` | 106 | 1,756 | 3,446 | 7,003 | 29,361 | 119,960 | 1,910,926 | 32,331,561 |

The time of a kernel moves in steps. A message of 1,025 bytes costs AVX-512
about as much as one of 4 KiB.

The next table has output of any length, read from a finished hasher in the
default build.

| Path | 64 bytes | 128 bytes | 256 bytes | 1 KiB | 64 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 116 (104 to 125) | 154 (151 to 181) | 168 (165 to 189) | 324 (300 to 363) | 21,068 (19,155 to 22,767) | 331,774 (308,025 to 359,204) |
| `X86Avx2` | 119 (110 to 157) | 177 (174 to 185) | 181 (178 to 184) | 408 (389 to 424) | 26,304 (25,105 to 26,959) | 412,454 (386,023 to 455,446) |
| `X86Sse2` | 119 (111 to 137) | 181 (178 to 191) | 182 (181 to 192) | 726 (715 to 748) | 46,750 (45,903 to 49,520) | 726,883 (713,568 to 778,368) |
| `Portable` | 119 (87 to 143) | 230 (225 to 271) | 453 (364 to 534) | 1,792 (1,509 to 2,128) | 113,781 (106,495 to 157,538) | 1,778,874 (1,337,260 to 1,995,922) |

### Batches

These are the times for 1 to 16 messages of one length, all together. A row
that names a path runs every group in its lanes. `hash_batch` chooses.

| Message | Path | 1 | 2 | 3 | 4 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 32 bytes | `X86Avx512` | 286 (258 to 296) | 280 (259 to 315) | 301 (291 to 401) | 320 (302 to 361) | 302 (269 to 346) | 376 (306 to 525) |
| 32 bytes | `X86Avx2` | 242 (229 to 254) | 246 (230 to 261) | 263 (254 to 575) | 262 (238 to 290) | 291 (260 to 332) | 639 (608 to 666) |
| 32 bytes | `X86Sse2` | 242 (215 to 255) | 240 (220 to 264) | 279 (254 to 350) | 269 (221 to 287) | 484 (438 to 550) | 1,035 (963 to 1,109) |
| 32 bytes | `Portable` | 108 (88 to 128) | 235 (180 to 296) | 407 (353 to 489) | 450 (373 to 541) | 823 (676 to 986) | 1,873 (1,672 to 2,281) |
| 32 bytes | `hash_batch` | 112 (90 to 146) | 252 (200 to 272) | 310 (292 to 335) | 321 (310 to 335) | 318 (281 to 390) | 440 (364 to 456) |
| 200 bytes | `X86Avx512` | 687 (653 to 717) | 710 (684 to 1,088) | 699 (652 to 735) | 730 (695 to 968) | 757 (728 to 794) | 802 (696 to 857) |
| 200 bytes | `X86Avx2` | 756 (744 to 769) | 775 (754 to 799) | 769 (746 to 791) | 774 (758 to 893) | 836 (770 to 874) | 1,684 (1,546 to 1,809) |
| 200 bytes | `X86Sse2` | 788 (748 to 817) | 818 (767 to 850) | 802 (748 to 846) | 790 (730 to 870) | 1,671 (1,554 to 1,769) | 3,355 (3,046 to 3,815) |
| 200 bytes | `Portable` | 484 (334 to 602) | 904 (707 to 1,034) | 1,402 (1,006 to 1,496) | 1,731 (1,375 to 2,142) | 3,684 (3,571 to 4,657) | 7,471 (6,316 to 8,101) |
| 200 bytes | `hash_batch` | 481 (374 to 505) | 709 (678 to 731) | 718 (672 to 819) | 743 (723 to 752) | 797 (758 to 808) | 856 (731 to 866) |
| 1,024 bytes | `X86Avx512` | 2,236 (2,170 to 2,994) | 2,274 (2,222 to 2,918) | 2,252 (2,227 to 2,336) | 2,292 (2,277 to 2,308) | 2,302 (2,269 to 2,326) | 2,390 (2,260 to 3,052) |
| 1,024 bytes | `X86Avx2` | 2,819 (2,791 to 2,875) | 2,828 (2,802 to 2,864) | 2,826 (2,798 to 2,858) | 2,843 (2,750 to 2,972) | 2,853 (2,836 to 3,636) | 5,756 (5,649 to 6,167) |
| 1,024 bytes | `X86Sse2` | 2,854 (2,730 to 2,970) | 2,829 (2,733 to 2,913) | 2,913 (2,788 to 2,939) | 2,890 (2,815 to 2,922) | 5,858 (5,588 to 6,467) | 11,615 (11,012 to 11,819) |
| 1,024 bytes | `Portable` | 1,576 (1,292 to 2,006) | 3,605 (2,962 to 4,415) | 5,266 (4,498 to 5,511) | 7,698 (5,193 to 8,174) | 14,642 (13,629 to 15,136) | 28,604 (24,166 to 32,812) |
| 1,024 bytes | `hash_batch` | 1,785 (1,316 to 1,963) | 2,249 (2,196 to 2,363) | 2,295 (2,285 to 2,305) | 2,321 (2,244 to 2,334) | 2,350 (2,315 to 2,465) | 2,429 (2,411 to 2,443) |
| 4,096 bytes | `X86Avx512` | 9,166 (9,083 to 9,884) | 9,189 (9,125 to 9,667) | 10,119 (9,377 to 10,742) | 9,274 (9,142 to 9,382) | 9,421 (9,196 to 9,606) | 9,665 (9,200 to 9,893) |
| 4,096 bytes | `X86Avx2` | 11,656 (11,520 to 11,970) | 11,683 (11,566 to 12,358) | 13,284 (11,818 to 13,881) | 11,729 (11,177 to 11,768) | 11,596 (11,529 to 11,895) | 23,243 (22,682 to 23,569) |
| 4,096 bytes | `X86Sse2` | 11,707 (11,232 to 12,283) | 11,923 (11,437 to 12,493) | 13,259 (11,609 to 13,920) | 12,007 (11,609 to 12,336) | 23,715 (23,096 to 27,454) | 47,376 (45,803 to 48,819) |
| 4,096 bytes | `Portable` | 8,468 (5,423 to 8,608) | 14,738 (13,997 to 16,528) | 20,054 (18,064 to 24,425) | 28,708 (23,936 to 32,702) | 56,293 (45,970 to 67,932) | 107,940 (91,773 to 131,857) |
| 4,096 bytes | `hash_batch` | 2,159 (2,144 to 2,166) | 4,299 (4,258 to 4,412) | 6,420 (6,352 to 6,503) | 8,556 (8,505 to 8,610) | 9,411 (9,095 to 9,531) | 9,562 (9,191 to 9,723) |

The same in the `native` build, medians alone.

| Message | Path | 1 | 2 | 3 | 4 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 32 bytes | `X86Avx512` | 240 | 214 | 226 | 216 | 246 | 294 |
| 32 bytes | `X86Avx2` | 155 | 154 | 149 | 160 | 215 | 430 |
| 32 bytes | `X86Sse2` | 172 | 180 | 182 | 183 | 357 | 726 |
| 32 bytes | `Portable` | 94 | 194 | 267 | 368 | 744 | 1,420 |
| 32 bytes | `hash_batch` | 98 | 197 | 225 | 226 | 281 | 301 |
| 200 bytes | `X86Avx512` | 544 | 511 | 640 | 512 | 734 | 804 |
| 200 bytes | `X86Avx2` | 428 | 391 | 414 | 442 | 659 | 1,329 |
| 200 bytes | `X86Sse2` | 466 | 405 | 425 | 418 | 1,190 | 2,434 |
| 200 bytes | `Portable` | 350 | 560 | 922 | 1,272 | 3,579 | 8,614 |
| 200 bytes | `hash_batch` | 365 | 481 | 515 | 533 | 794 | 832 |
| 1,024 bytes | `X86Avx512` | 2,305 | 2,418 | 2,316 | 2,356 | 2,431 | 2,437 |
| 1,024 bytes | `X86Avx2` | 2,041 | 2,135 | 2,065 | 2,070 | 2,137 | 4,505 |
| 1,024 bytes | `X86Sse2` | 2,075 | 2,081 | 2,088 | 2,106 | 4,246 | 8,409 |
| 1,024 bytes | `Portable` | 1,588 | 3,367 | 5,231 | 6,697 | 13,284 | 27,312 |
| 1,024 bytes | `hash_batch` | 1,835 | 2,332 | 2,361 | 2,383 | 2,416 | 2,452 |
| 4,096 bytes | `X86Avx512` | 9,341 | 9,328 | 9,370 | 9,625 | 9,728 | 9,857 |
| 4,096 bytes | `X86Avx2` | 8,362 | 8,395 | 8,406 | 8,566 | 8,869 | 17,738 |
| 4,096 bytes | `X86Sse2` | 9,013 | 8,429 | 8,434 | 8,590 | 17,089 | 34,232 |
| 4,096 bytes | `Portable` | 7,004 | 14,061 | 21,537 | 28,206 | 57,951 | 114,980 |
| 4,096 bytes | `hash_batch` | 2,129 | 4,263 | 6,447 | 8,611 | 9,806 | 9,963 |

A group of messages costs the lanes as much as its longest message, however few
there are. A message of more than one chunk also fills lanes alone. `hash_batch`
therefore takes the lanes when four times the cost of the messages alone is at
least seven times the blocks of the longest and four more. The cost alone is the
number of blocks, or 24 for a message of more than one chunk. That gives lanes
to three messages of one block, to two of four or sixteen blocks, and to five of
4 KiB.

### What each kernel gains

- `X86Avx512` is the fastest path from two chunks on in the default build. On long messages it is
  more than twice as fast as `X86Avx2` there.
- `X86Avx2` is about twice as fast as `X86Sse2` from eight chunks on.
- `X86Sse2` is more than twice as fast as `Portable` on long messages.
- `Portable` is the fastest path for one compression at a time. The other paths
  use it for messages of one chunk.

The load of a block into a 512-bit vector is unsafe code. Built from eight
integers in safe code, it leaves the compiler short of registers in the rounds.
The kernel then takes about 8 percent longer on 64 KiB. The other vectors are
loaded in safe code, which the compiler turns into whole loads.

A single compression in vectors has no kernel on x86-64. On 64 bytes the
lower quartile of the portable path was 117 ns, and those of compressions with
AVX-512, AVX2, SSSE3 and SSE2 were 145, 175, 179 and 192 ns. A rotation in inline assembly made the portable
compression 1 to 4 percent faster, within the spread of half the runs, so it is
not used either.

### WebAssembly

The kernel for `simd128` is safe code. These are medians in nanoseconds under
Node.js 27, with the least and the greatest of 25 batches in brackets. A caller
outside the repository timed them from JavaScript, startup excluded. It built
the module once without and once with `simd128`.

| Operation | No `simd128`, `Portable` | With `simd128`, `Portable` | With `simd128`, `Wasm32Simd128` |
| --- | --- | --- | --- |
| `hash`, 64 bytes | 159 (141 to 177) | 145 (102 to 163) | 147 (101 to 172) |
| `hash`, 1 KiB | 2,265 (2,017 to 2,753) | 2,050 (1,599 to 2,470) | 2,303 (2,006 to 2,940) |
| `hash`, 2 KiB | 4,262 (3,215 to 5,093) | 4,969 (4,923 to 5,028) | 3,491 (3,282 to 4,655) |
| `hash`, 3 KiB | 6,829 (5,105 to 7,696) | 6,460 (4,902 to 8,832) | 3,519 (3,364 to 3,951) |
| `hash`, 4 KiB | 8,721 (7,519 to 9,984) | 8,100 (6,502 to 10,127) | 3,627 (3,528 to 6,158) |
| `hash`, 16 KiB | 36,824 (27,697 to 43,792) | 28,552 (26,257 to 39,383) | 14,434 (13,365 to 97,320) |
| `hash`, 64 KiB | 147,388 (115,837 to 164,122) | 147,175 (105,983 to 160,509) | 55,750 (53,776 to 70,592) |
| `hash`, 1 MiB | 2,323,967 (1,764,469 to 3,359,037) | 2,236,024 (1,854,346 to 2,455,423) | 856,419 (832,104 to 1,002,454) |
| Output, 64 bytes | 153 (112 to 170) | 152 (110 to 208) | 141 (116 to 433) |
| Output, 1 KiB | 2,031 (1,620 to 2,221) | 2,119 (1,636 to 2,493) | 889 (828 to 2,055) |
| Output, 64 KiB | 145,844 (121,263 to 222,052) | 140,025 (117,308 to 166,370) | 53,489 (50,607 to 88,573) |
| 2 messages of 32 bytes | 293 (222 to 469) | 314 (236 to 367) | 345 (311 to 867) |
| 4 messages of 32 bytes | 642 (476 to 1,368) | 611 (563 to 889) | 370 (292 to 2,684) |
| 2 messages of 1,024 bytes | 4,385 (3,323 to 24,760) | 4,501 (4,013 to 6,554) | 3,391 (3,191 to 4,759) |
| 4 messages of 1,024 bytes | 8,350 (8,156 to 23,774) | 6,797 (6,733 to 10,642) | 3,351 (3,244 to 4,253) |
| 2 messages of 4,096 bytes | 19,788 (15,998 to 59,242) | 16,812 (14,012 to 18,714) | 13,731 (13,436 to 18,822) |
| 4 messages of 4,096 bytes | 37,727 (29,946 to 89,844) | 36,296 (27,640 to 42,414) | 14,958 (13,737 to 32,308) |

From 4 KiB on, the kernel takes a third to a half of the time of the portable
path. Two messages gain less or nothing, because half of the lanes are idle.

### Against the source of the move

The source is the BLAKE3 module of PurRDF at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`. One program links both and times
them in 61 alternating pairs of batches. This is the median over the pairs of
the time here divided by the time there, with the quartiles in brackets, so
less than one is faster here. The builds are release for `x86-64`, release for
`native`, and `x86-64` with fat link-time optimization in one codegen unit. Each
crate chooses its path, or runs the one that the row names.

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| `hash` | 64 bytes | 0.63 (0.63 to 0.63) | 0.54 (0.53 to 0.56) | 0.65 (0.48 to 0.69) |
| `hash` | 1 KiB | 0.52 (0.50 to 0.62) | 0.61 (0.60 to 0.69) | 0.70 (0.50 to 0.72) |
| `hash` | 4 KiB | 1.00 (1.00 to 1.01) | 1.01 (1.00 to 1.01) | 1.00 (1.00 to 1.00) |
| `hash` | 64 KiB | 0.97 (0.96 to 0.97) | 0.97 (0.97 to 0.98) | 0.95 (0.95 to 0.96) |
| `hash` | 1 MiB | 0.96 (0.95 to 0.99) | 0.98 (0.96 to 0.99) | 1.03 (1.03 to 1.05) |
| `hash` | 16 MiB | 1.02 (0.89 to 1.13) | 1.12 (0.96 to 1.24) | 0.95 (0.84 to 1.12) |
| `keyed_hash` | 64 bytes | 0.66 (0.64 to 0.78) | 0.64 (0.63 to 0.70) | 0.67 (0.53 to 0.69) |
| `keyed_hash` | 1 KiB | 0.51 (0.50 to 0.55) | 0.60 (0.60 to 0.62) | 0.68 (0.67 to 0.70) |
| `keyed_hash` | 4 KiB | 1.00 (0.99 to 1.01) | 1.01 (1.01 to 1.01) | 1.00 (1.00 to 1.01) |
| `keyed_hash` | 64 KiB | 0.97 (0.96 to 0.98) | 0.97 (0.97 to 0.98) | 0.96 (0.95 to 0.96) |
| `keyed_hash` | 1 MiB | 0.97 (0.95 to 1.00) | 0.98 (0.97 to 0.99) | 1.03 (1.02 to 1.04) |
| `keyed_hash` | 16 MiB | 1.00 (0.89 to 1.08) | 1.12 (1.00 to 1.20) | 1.06 (0.94 to 1.16) |
| `Hasher`, parts of 8 KiB | 64 bytes | 1.06 (1.03 to 1.09) | 1.00 (0.99 to 1.02) | 1.14 (1.10 to 1.18) |
| `Hasher`, parts of 8 KiB | 1 KiB | 1.03 (1.01 to 1.04) | 1.05 (1.03 to 1.11) | 1.05 (1.04 to 1.06) |
| `Hasher`, parts of 8 KiB | 4 KiB | 1.05 (1.04 to 1.06) | 1.04 (1.03 to 1.05) | 1.05 (1.05 to 1.05) |
| `Hasher`, parts of 8 KiB | 64 KiB | 1.01 (0.99 to 1.02) | 1.00 (0.99 to 1.01) | 1.00 (0.99 to 1.01) |
| `Hasher`, parts of 8 KiB | 1 MiB | 1.02 (1.01 to 1.03) | 1.01 (1.00 to 1.01) | 1.01 (1.01 to 1.02) |
| `Hasher`, parts of 8 KiB | 16 MiB | 1.02 (0.99 to 1.08) | 0.93 (0.86 to 1.03) | 1.00 (0.91 to 1.08) |
| `RecordHasher` | 64 bytes | 1.02 (0.99 to 1.04) | 1.02 (1.00 to 1.03) | 1.13 (1.04 to 1.16) |
| `RecordHasher` | 1 KiB | 0.62 (0.62 to 0.63) | 0.63 (0.63 to 0.74) | 0.63 (0.62 to 0.64) |
| `RecordHasher` | 4 KiB | 1.01 (1.00 to 1.02) | 1.03 (1.02 to 1.03) | 1.01 (1.01 to 1.02) |
| `RecordHasher` | 64 KiB | 0.97 (0.96 to 0.99) | 0.97 (0.97 to 0.98) | 0.95 (0.94 to 0.96) |
| `RecordHasher` | 1 MiB | 0.98 (0.96 to 0.99) | 0.99 (0.98 to 1.00) | 0.97 (0.96 to 0.98) |
| `RecordHasher` | 16 MiB | 1.07 (0.90 to 1.20) | 1.04 (0.90 to 1.16) | 1.00 (0.78 to 1.18) |
| `hash_xof` of 3 bytes | 64 bytes | 1.03 (1.00 to 1.12) | 1.07 (1.05 to 1.15) | 1.03 (1.01 to 1.05) |
| `hash_xof` of 3 bytes | 1 KiB | 0.23 (0.23 to 0.23) | 0.21 (0.21 to 0.21) | 0.23 (0.23 to 0.23) |
| `hash_xof` of 3 bytes | 4 KiB | 0.21 (0.20 to 0.22) | 0.18 (0.17 to 0.19) | 0.23 (0.21 to 0.23) |
| `hash_xof` of 3 bytes | 64 KiB | 0.22 (0.21 to 0.23) | 0.20 (0.19 to 0.20) | 0.21 (0.20 to 0.23) |
| `hash_xof` of 3 bytes | 1 MiB | 0.24 (0.22 to 0.28) | 0.23 (0.20 to 0.27) | 0.23 (0.22 to 0.24) |
| `hash_xof` of 3 bytes | 16 MiB | 0.41 (0.35 to 0.47) | 0.34 (0.29 to 0.41) | 0.48 (0.45 to 0.54) |
| `X86Avx2` | 64 bytes | 0.48 (0.48 to 0.66) | 0.57 (0.50 to 0.67) | 0.49 (0.49 to 0.50) |
| `X86Avx2` | 1 KiB | 0.51 (0.50 to 0.64) | 0.60 (0.59 to 0.81) | 0.66 (0.50 to 0.70) |
| `X86Avx2` | 4 KiB | 0.90 (0.89 to 0.92) | 0.91 (0.90 to 0.92) | 0.93 (0.91 to 0.94) |
| `X86Avx2` | 64 KiB | 0.88 (0.87 to 0.89) | 0.98 (0.97 to 0.98) | 0.95 (0.95 to 0.95) |
| `X86Avx2` | 1 MiB | 0.92 (0.90 to 0.93) | 0.95 (0.94 to 0.97) | 0.93 (0.93 to 0.95) |
| `X86Avx2` | 16 MiB | 0.96 (0.85 to 1.10) | 0.93 (0.82 to 1.13) | 0.94 (0.81 to 1.07) |
| `X86Sse2` | 64 bytes | 0.41 (0.41 to 0.45) | 0.61 (0.58 to 0.62) | 0.42 (0.42 to 0.54) |
| `X86Sse2` | 1 KiB | 0.45 (0.45 to 0.51) | 0.77 (0.58 to 0.79) | 0.45 (0.44 to 0.45) |
| `X86Sse2` | 4 KiB | 0.93 (0.92 to 0.94) | 0.98 (0.98 to 0.99) | 0.93 (0.93 to 0.94) |
| `X86Sse2` | 64 KiB | 0.97 (0.96 to 0.98) | 0.99 (0.96 to 1.04) | 0.95 (0.94 to 0.96) |
| `X86Sse2` | 1 MiB | 0.97 (0.97 to 0.98) | 1.00 (0.99 to 1.00) | 0.96 (0.95 to 0.96) |
| `X86Sse2` | 16 MiB | 0.99 (0.96 to 1.00) | 1.00 (0.97 to 1.02) | 0.96 (0.92 to 1.02) |
| `Portable` | 64 bytes | 0.98 (0.96 to 1.01) | 0.79 (0.79 to 0.85) | 0.98 (0.97 to 1.00) |
| `Portable` | 1 KiB | 1.02 (0.98 to 1.13) | 1.04 (1.02 to 1.08) | 1.01 (0.99 to 1.03) |
| `Portable` | 4 KiB | 1.02 (0.99 to 1.03) | 1.04 (1.04 to 1.06) | 1.01 (0.99 to 1.03) |
| `Portable` | 64 KiB | 1.02 (0.97 to 1.06) | 1.04 (1.03 to 1.12) | 1.02 (0.98 to 1.06) |
| `Portable` | 1 MiB | 1.02 (0.99 to 1.04) | 1.06 (1.04 to 1.11) | 1.02 (1.01 to 1.03) |
| `Portable` | 16 MiB | 1.02 (0.91 to 1.12) | 1.06 (0.99 to 1.17) | 1.01 (0.98 to 1.06) |

A batch in the same three builds:

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| 1 message | 32 each | 0.32 (0.32 to 0.33) | 0.34 (0.33 to 0.36) | 0.36 (0.32 to 0.41) |
| 1 message | 64 each | 0.38 (0.37 to 0.38) | 0.34 (0.32 to 0.36) | 0.31 (0.30 to 0.33) |
| 1 message | 200 each | 0.49 (0.49 to 0.50) | 0.61 (0.49 to 0.63) | 0.48 (0.48 to 0.49) |
| 1 message | 1,024 each | 0.57 (0.57 to 0.58) | 0.55 (0.55 to 0.59) | 0.58 (0.56 to 0.72) |
| 1 message | 4,096 each | 0.23 (0.22 to 0.23) | 0.22 (0.22 to 0.23) | 0.23 (0.22 to 0.23) |
| 2 messages | 32 each | 0.61 (0.60 to 0.61) | 0.67 (0.64 to 0.73) | 0.61 (0.60 to 0.62) |
| 2 messages | 64 each | 0.66 (0.58 to 0.69) | 0.56 (0.55 to 0.65) | 0.58 (0.57 to 0.59) |
| 2 messages | 200 each | 0.93 (0.91 to 0.94) | 0.93 (0.91 to 0.94) | 0.95 (0.94 to 0.96) |
| 2 messages | 1,024 each | 0.95 (0.94 to 0.96) | 0.95 (0.94 to 0.97) | 0.96 (0.96 to 0.96) |
| 2 messages | 4,096 each | 0.45 (0.44 to 0.45) | 0.44 (0.44 to 0.44) | 0.44 (0.44 to 0.45) |
| 4 messages | 32 each | 0.86 (0.84 to 0.87) | 0.85 (0.83 to 0.88) | 0.92 (0.88 to 0.93) |
| 4 messages | 64 each | 0.86 (0.85 to 0.88) | 0.84 (0.83 to 0.86) | 0.91 (0.86 to 0.93) |
| 4 messages | 200 each | 0.93 (0.92 to 0.93) | 0.94 (0.91 to 0.95) | 0.94 (0.93 to 0.95) |
| 4 messages | 1,024 each | 0.95 (0.94 to 0.95) | 0.95 (0.94 to 0.96) | 0.95 (0.94 to 0.96) |
| 4 messages | 4,096 each | 0.88 (0.87 to 0.89) | 0.87 (0.86 to 0.87) | 0.89 (0.87 to 0.90) |
| 8 messages | 32 each | 0.86 (0.79 to 0.90) | 0.85 (0.83 to 0.87) | 0.91 (0.88 to 0.94) |
| 8 messages | 64 each | 0.86 (0.84 to 0.88) | 0.83 (0.82 to 0.84) | 0.91 (0.89 to 0.93) |
| 8 messages | 200 each | 0.92 (0.91 to 0.93) | 0.92 (0.91 to 0.93) | 0.94 (0.92 to 0.95) |
| 8 messages | 1,024 each | 0.94 (0.93 to 0.95) | 0.93 (0.92 to 0.94) | 0.93 (0.93 to 0.94) |
| 8 messages | 4,096 each | 0.93 (0.93 to 0.94) | 0.93 (0.93 to 0.94) | 0.94 (0.93 to 0.94) |
| 16 messages | 32 each | 0.86 (0.82 to 0.87) | 0.82 (0.81 to 0.85) | 0.89 (0.86 to 0.91) |
| 16 messages | 64 each | 0.86 (0.84 to 0.87) | 0.80 (0.80 to 0.81) | 0.89 (0.85 to 0.93) |
| 16 messages | 200 each | 0.92 (0.91 to 0.92) | 0.88 (0.86 to 0.91) | 0.92 (0.91 to 0.95) |
| 16 messages | 1,024 each | 0.91 (0.91 to 0.92) | 0.91 (0.91 to 0.92) | 0.93 (0.92 to 0.93) |
| 16 messages | 4,096 each | 0.92 (0.92 to 0.92) | 0.93 (0.92 to 0.94) | 0.93 (0.91 to 0.94) |
| 64 messages | 32 each | 0.87 (0.85 to 0.88) | 0.85 (0.82 to 0.87) | 0.91 (0.89 to 0.92) |
| 64 messages | 64 each | 0.86 (0.83 to 0.92) | 0.80 (0.80 to 0.82) | 0.89 (0.87 to 0.91) |
| 64 messages | 200 each | 0.92 (0.90 to 0.95) | 0.90 (0.88 to 0.92) | 0.94 (0.93 to 0.95) |
| 64 messages | 1,024 each | 0.93 (0.91 to 0.94) | 0.92 (0.91 to 0.93) | 0.94 (0.92 to 0.96) |
| 64 messages | 4,096 each | 0.92 (0.92 to 0.94) | 0.92 (0.92 to 0.94) | 0.92 (0.92 to 0.94) |

Most rows are as fast as the source or faster. Output from 1 KiB on takes about
a fifth of the time, because its blocks run side by side. These rows are slower
beyond the spread:

- A `Hasher` of 64 bytes takes up to 6 percent longer, and 14 percent in the
  build with fat link-time optimization. A `RecordHasher` takes 2 and
  13 percent, and 64 bytes of output take 3 to 7 percent. All overwrite what
  they hold when they are dropped, which the source does not do. For a hasher
  that alone takes 1 to 7 ns. A smaller program with the same fat build shows
  4 percent for `RecordHasher` in place of 13.
- A `Hasher` that is fed 1 to 4 KiB takes 3 to 5 percent longer. It
  overwrites the bytes that it has buffered, too. At 1 MiB it takes 1 to
  2 percent longer.
- `hash` and `RecordHasher` take up to 3 percent longer on 4 KiB. That size is an
  exception: `hash` of 2, 3, 5, 8 and 16 KiB and of 100,000 bytes takes 2 to 11
  percent less.
- `hash` and `keyed_hash` of 1 MiB take 3 percent longer in the build with fat
  link-time optimization, and 2 to 4 percent less in the others.
- `Portable` takes 4 to 6 percent longer in the `native` build from 1 KiB on, and
  up to 2 percent longer in the others. The source rotates in inline assembly,
  and this path has no unsafe code.
- A message of less than 64 bytes takes 6 to 14 ns longer than the portable path
  of the source, which is 6 to 17 percent. The tables do not show that case.

The figures of the fat build depend on where the linker puts the loops. Between
builds with the same kernels, the row for 64 KiB moved from 0.93 to 1.03 and the
row for 1 MiB from 0.96 to 1.03. The rows for 16 MiB, which do not fit the
cache, move with the use of memory by other work.

### 64-bit Arm

The kernel for NEON is not measured. It has two parts: the four lanes, and a
single compression whose four quarter rounds share a vector. The CI job
`NEON kernels` compares both with the portable path and times them on every
change. Its figures decide what stays:

| Part | Rows that decide | It stays if |
| --- | --- | --- |
| Lanes | `aarch64-neon` against `portable` at 2 KiB and more, `output` at 128 bytes and more, batches of 4 | It is faster beyond the spread |
| Single compression | `aarch64-neon` against `portable` at 64 bytes and 1 KiB | It is faster beyond the spread at both |

Without the single compression the path uses the portable one, as the paths of
x86-64 do.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3 and
rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the machine busy
during the runs, which widens the spread and moves single rows. The first
tables are the run with the least spread of three. Compare the rows of one
build with each other, not one build with the next. Repeat the measurement with
the command below.

```sh
make bench CRATE=thin-rust-blake3
```

The benchmark warms up, doubles the calls in a batch until it takes 4 ms and
then times 25 batches. It prints each path that the machine can run.

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for
  each of them.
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
- Overwriting secrets on drop costs a hasher a few nanoseconds and the time to
  fill the bytes it has buffered.
- The portable path is safe code. A rotation in inline assembly would gain a few
  percent and make it unsafe.
- `hash_with_join` calls your workers once for each cut. A least piece that is
  too short spends the gain on scheduling.
- The hardware paths add calls into functions compiled for a processor feature,
  each behind a check, and the load of a 512-bit vector. All unsafe code is in
  `src/kernel.rs`.
