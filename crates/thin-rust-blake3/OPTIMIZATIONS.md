<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-blake3`

BLAKE3 cuts a message into chunks of 1,024 bytes and joins them in a binary
tree. A chunk is hashed block by block, 64 bytes at a time. Different chunks do
not wait for each other, so several run side by side in the lanes of a vector.
See the [README](README.md) for the items.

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

| Operation | 64 bytes | 1 KiB | 1,025 bytes | 2 KiB | 4 KiB | 16 KiB | 64 KiB | 1 MiB | 16 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 116 (80 to 131) | 2,044 (1,803 to 2,572) | 2,007 (1,458 to 3,835) | 2,059 (1,932 to 2,365) | 2,177 (2,122 to 2,658) | 2,725 (2,570 to 3,251) | 8,514 (7,362 to 11,010) | 146,912 (110,847 to 288,284) | 5,957,506 (4,623,464 to 7,391,959) |
| `X86Avx2` | 104 (80 to 126) | 2,019 (1,898 to 2,174) | 2,265 (1,645 to 6,152) | 3,059 (2,977 to 3,540) | 3,225 (3,018 to 4,689) | 6,413 (6,260 to 6,601) | 18,365 (16,253 to 21,493) | 312,510 (280,652 to 408,475) | 10,640,193 (8,629,279 to 13,600,787) |
| `X86Sse2` | 98 (82 to 119) | 1,431 (1,273 to 1,886) | 2,434 (2,227 to 3,271) | 2,985 (2,859 to 3,413) | 3,239 (3,041 to 3,476) | 14,024 (11,499 to 18,071) | 40,346 (36,655 to 65,492) | 588,118 (531,337 to 676,010) | 13,363,964 (11,398,439 to 29,533,908) |
| `Portable` | 115 (84 to 139) | 2,023 (1,845 to 3,639) | 2,115 (1,518 to 2,895) | 3,406 (2,662 to 5,232) | 8,426 (7,580 to 10,727) | 30,986 (21,802 to 41,229) | 113,472 (71,744 to 144,598) | 1,202,571 (1,116,311 to 1,476,930) | 28,929,428 (17,272,277 to 47,639,548) |
| `hash` | 82 (79 to 119) | 2,029 (1,255 to 2,913) | 2,238 (1,494 to 4,622) | 2,041 (1,949 to 2,415) | 2,161 (2,083 to 2,530) | 2,590 (2,509 to 2,845) | 8,110 (7,124 to 10,039) | 145,035 (136,336 to 256,664) | 5,243,099 (3,038,831 to 6,123,940) |
| `keyed_hash` | 126 (81 to 147) | 2,329 (1,775 to 3,407) | 2,340 (1,601 to 2,936) | 2,023 (1,970 to 2,129) | 2,359 (2,122 to 3,097) | 2,596 (2,513 to 2,950) | 9,589 (8,379 to 15,373) | 135,927 (121,799 to 159,777) | 4,316,830 (3,510,936 to 5,659,516) |
| `Hasher`, one `update` | 190 (187 to 282) | 1,786 (1,396 to 2,358) | 1,782 (1,545 to 2,773) | 2,193 (2,078 to 2,390) | 2,430 (2,286 to 3,600) | 2,905 (2,735 to 3,311) | 11,431 (7,562 to 18,616) | 182,830 (137,508 to 227,324) | 4,695,422 (4,207,053 to 6,421,566) |
| `RecordHasher`, one `update` | 135 (105 to 241) | 1,615 (1,286 to 2,500) | 2,380 (1,703 to 2,549) | 2,035 (1,960 to 2,188) | 2,267 (2,139 to 3,320) | 2,265 (2,071 to 3,159) | 7,439 (7,088 to 8,140) | 168,879 (153,533 to 237,998) | 4,602,057 (3,102,636 to 5,132,589) |

A build for a newer processor changes the code of each path. These are the
medians of a build for the processor of the machine, `target-cpu=native`.

| Path | 64 bytes | 1 KiB | 1,025 bytes | 2 KiB | 4 KiB | 16 KiB | 64 KiB | 1 MiB | 16 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 76 | 1,270 | 1,536 | 1,948 | 1,924 | 2,715 | 12,775 | 171,876 | 7,258,159 |
| `X86Avx2` | 84 | 1,272 | 1,457 | 1,851 | 2,082 | 4,937 | 18,399 | 296,189 | 10,165,654 |
| `X86Sse2` | 92 | 1,326 | 1,647 | 1,991 | 1,998 | 9,106 | 34,947 | 564,797 | 10,451,444 |
| `Portable` | 103 | 1,473 | 1,500 | 2,224 | 6,309 | 30,102 | 116,174 | 1,977,228 | 35,850,914 |

The time of a kernel moves in steps. A message of 1,281 bytes costs AVX-512
about as much as one of 4 KiB.

### Where the lanes start

A group of lanes that is mostly idle takes longer than its chunks one after the
other. These are the most bytes that a path hashes one chunk at a time, as a
whole message or as the end of a long one:

| Path | Bytes | A group costs as much as |
| --- | --- | --- |
| `X86Avx512` | 1,280 | 24 blocks alone |
| `X86Avx2`, `X86Sse2` | 1,536 | 25 to 35 blocks alone |
| `Wasm32Simd128` | 2,240 | 34 blocks alone |
| `Aarch64Neon` | 2,688 | 40 blocks alone |

Timed in alternating pairs against `Portable`, a message of 1,025 bytes takes
0.97 to 1.00 of its time on every path of x86-64 and on WebAssembly. In lanes
alone it took 1.16 to 1.86 times as long on x86-64 and 1.70 on WebAssembly.
Against the source of the move, whose lanes take every message of more than one
chunk, it takes 0.49 to 0.73. The ends of longer messages gain as well: 9 KiB
takes `X86Avx2` 0.76 to 0.81 of the time of the source.

The size is a compromise between builds. At 1,792 bytes the four lanes of the
default build take 1.06 to 1.16 times as long as `Portable`, with quartiles from
0.92 to 1.24, and those of the `native` build 0.80 to 0.94.

The next table has output of any length, read from a finished hasher in the
default build.

| Path | 64 bytes | 128 bytes | 256 bytes | 1 KiB | 64 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 134 (116 to 173) | 171 (155 to 247) | 188 (172 to 467) | 361 (292 to 675) | 22,755 (20,632 to 36,204) | 329,402 (275,089 to 425,912) |
| `X86Avx2` | 129 (102 to 219) | 191 (180 to 338) | 193 (183 to 230) | 492 (413 to 1,089) | 28,009 (25,854 to 38,282) | 461,274 (433,207 to 860,076) |
| `X86Sse2` | 117 (115 to 218) | 196 (187 to 292) | 185 (175 to 213) | 732 (713 to 827) | 48,707 (45,694 to 50,477) | 765,009 (731,474 to 860,189) |
| `Portable` | 133 (111 to 257) | 259 (218 to 306) | 415 (318 to 542) | 1,663 (1,309 to 2,572) | 125,286 (102,190 to 140,371) | 2,152,268 (1,844,780 to 2,469,082) |

### Batches

These are the times for 1 to 16 messages of one length, all together. A row
that names a path runs every group in its lanes. `hash_batch` chooses.

| Message | Path | 1 | 2 | 3 | 4 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 32 bytes | `X86Avx512` | 296 (254 to 569) | 324 (277 to 382) | 354 (297 to 536) | 322 (313 to 383) | 354 (330 to 400) | 295 (218 to 387) |
| 32 bytes | `X86Avx2` | 269 (255 to 327) | 306 (265 to 356) | 295 (270 to 366) | 248 (239 to 287) | 307 (273 to 369) | 518 (412 to 727) |
| 32 bytes | `X86Sse2` | 299 (261 to 406) | 317 (284 to 446) | 329 (299 to 474) | 287 (244 to 340) | 548 (457 to 675) | 827 (704 to 1,100) |
| 32 bytes | `Portable` | 149 (94 to 255) | 258 (178 to 330) | 393 (276 to 497) | 354 (334 to 525) | 785 (660 to 1,000) | 1,282 (983 to 1,824) |
| 32 bytes | `hash_batch` | 142 (107 to 170) | 305 (242 to 390) | 347 (312 to 512) | 331 (313 to 449) | 354 (328 to 407) | 312 (251 to 457) |
| 200 bytes | `X86Avx512` | 686 (635 to 725) | 862 (726 to 1,016) | 744 (679 to 1,753) | 711 (690 to 796) | 738 (709 to 791) | 569 (530 to 809) |
| 200 bytes | `X86Avx2` | 881 (810 to 1,313) | 941 (818 to 1,430) | 904 (872 to 1,611) | 806 (753 to 970) | 895 (844 to 998) | 1,321 (1,108 to 1,570) |
| 200 bytes | `X86Sse2` | 914 (801 to 1,412) | 893 (782 to 1,303) | 885 (798 to 1,309) | 830 (729 to 986) | 1,649 (1,474 to 1,872) | 2,516 (2,299 to 3,535) |
| 200 bytes | `Portable` | 521 (340 to 794) | 1,067 (744 to 1,889) | 1,639 (1,372 to 2,919) | 1,628 (1,365 to 2,458) | 3,485 (2,952 to 4,171) | 4,727 (4,113 to 5,898) |
| 200 bytes | `hash_batch` | 562 (469 to 744) | 734 (707 to 1,018) | 747 (722 to 1,093) | 740 (698 to 1,061) | 777 (717 to 838) | 635 (572 to 731) |
| 1,024 bytes | `X86Avx512` | 2,255 (2,191 to 3,252) | 2,461 (2,217 to 5,794) | 2,353 (2,242 to 3,293) | 2,285 (2,242 to 2,440) | 2,310 (2,237 to 2,436) | 1,900 (1,726 to 2,851) |
| 1,024 bytes | `X86Avx2` | 2,994 (2,799 to 4,247) | 3,050 (2,914 to 5,841) | 2,960 (2,787 to 3,272) | 2,959 (2,866 to 3,451) | 2,936 (2,754 to 3,328) | 4,647 (4,208 to 6,220) |
| 1,024 bytes | `X86Sse2` | 3,058 (2,856 to 3,769) | 2,918 (2,673 to 3,124) | 3,050 (2,843 to 3,849) | 2,864 (2,700 to 3,223) | 5,751 (5,458 to 6,495) | 9,077 (8,226 to 12,741) |
| 1,024 bytes | `Portable` | 1,493 (1,298 to 1,915) | 2,860 (2,602 to 3,838) | 4,819 (3,981 to 7,446) | 5,911 (5,160 to 7,643) | 12,583 (10,438 to 15,981) | 17,959 (16,127 to 24,740) |
| 1,024 bytes | `hash_batch` | 1,350 (1,265 to 2,015) | 2,334 (2,206 to 2,548) | 2,312 (2,188 to 2,784) | 2,348 (2,232 to 2,749) | 2,315 (1,510 to 2,582) | 1,952 (1,791 to 2,294) |
| 4,096 bytes | `X86Avx512` | 8,989 (8,767 to 9,448) | 9,440 (9,211 to 12,564) | 9,262 (8,867 to 9,969) | 9,246 (9,059 to 10,139) | 7,539 (6,736 to 9,139) | 7,427 (7,108 to 10,067) |
| 4,096 bytes | `X86Avx2` | 12,096 (11,894 to 12,972) | 12,483 (12,122 to 15,847) | 12,284 (11,826 to 13,262) | 12,335 (11,951 to 13,315) | 9,312 (8,673 to 12,543) | 19,713 (16,747 to 26,603) |
| 4,096 bytes | `X86Sse2` | 11,903 (11,240 to 15,430) | 12,444 (11,940 to 15,793) | 11,976 (11,267 to 14,411) | 11,961 (11,235 to 14,040) | 19,204 (17,320 to 21,476) | 37,016 (34,123 to 49,173) |
| 4,096 bytes | `Portable` | 5,711 (5,407 to 13,667) | 17,073 (15,795 to 21,502) | 18,933 (16,507 to 23,177) | 26,497 (21,822 to 32,718) | 37,470 (33,855 to 50,105) | 80,874 (66,982 to 96,659) |
| 4,096 bytes | `hash_batch` | 2,137 (2,092 to 2,315) | 4,422 (4,295 to 6,002) | 6,396 (6,221 to 7,069) | 8,685 (8,289 to 10,690) | 7,461 (7,101 to 8,533) | 7,874 (7,209 to 10,529) |

The same in the `native` build, medians alone.

| Message | Path | 1 | 2 | 3 | 4 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 32 bytes | `X86Avx512` | 288 | 316 | 276 | 284 | 351 | 295 |
| 32 bytes | `X86Avx2` | 212 | 226 | 210 | 203 | 291 | 493 |
| 32 bytes | `X86Sse2` | 225 | 228 | 206 | 219 | 450 | 787 |
| 32 bytes | `Portable` | 115 | 232 | 289 | 419 | 773 | 1,258 |
| 32 bytes | `hash_batch` | 116 | 225 | 253 | 327 | 325 | 323 |
| 200 bytes | `X86Avx512` | 722 | 863 | 642 | 730 | 738 | 837 |
| 200 bytes | `X86Avx2` | 569 | 609 | 489 | 589 | 653 | 1,224 |
| 200 bytes | `X86Sse2` | 602 | 611 | 501 | 587 | 1,175 | 2,410 |
| 200 bytes | `Portable` | 484 | 983 | 1,073 | 1,855 | 2,921 | 6,751 |
| 200 bytes | `hash_batch` | 457 | 757 | 619 | 749 | 728 | 711 |
| 1,024 bytes | `X86Avx512` | 2,449 | 2,373 | 2,228 | 2,429 | 2,259 | 2,448 |
| 1,024 bytes | `X86Avx2` | 2,108 | 2,117 | 1,544 | 2,189 | 2,147 | 4,268 |
| 1,024 bytes | `X86Sse2` | 2,054 | 2,117 | 1,837 | 2,073 | 4,157 | 8,391 |
| 1,024 bytes | `Portable` | 1,777 | 3,548 | 4,752 | 7,147 | 10,563 | 20,800 |
| 1,024 bytes | `hash_batch` | 1,684 | 2,351 | 2,198 | 2,454 | 2,342 | 2,288 |
| 4,096 bytes | `X86Avx512` | 9,789 | 8,759 | 8,723 | 9,733 | 9,163 | 9,426 |
| 4,096 bytes | `X86Avx2` | 8,459 | 7,736 | 8,290 | 8,656 | 8,672 | 17,537 |
| 4,096 bytes | `X86Sse2` | 8,769 | 7,464 | 7,882 | 8,950 | 16,826 | 33,779 |
| 4,096 bytes | `Portable` | 7,686 | 12,665 | 20,120 | 31,407 | 45,382 | 117,625 |
| 4,096 bytes | `hash_batch` | 2,323 | 3,856 | 6,084 | 9,012 | 9,601 | 9,990 |

A group of messages costs the lanes as much as its longest message, however few
there are. A message of more than one chunk also fills lanes alone. `hash_batch`
therefore takes the lanes when four times the cost of the messages alone is at
least `B` times the blocks of the longest and four more. The cost alone is the
number of blocks, or `M` for a message that is long enough for the lanes. `B` and
`M` are 7 and 24 on x86-64, 9 and 37 on WebAssembly, and 10 and 42 on Arm. On
x86-64 that gives lanes to three messages of one block, to two of four or sixteen
blocks, and to five of 4 KiB. The other two take four, three and four.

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
| `hash`, 64 bytes | 122 (121 to 574) | 95 (92 to 138) | 96 (93 to 126) |
| `hash`, 1 KiB | 1,952 (1,928 to 3,183) | 1,508 (1,421 to 1,796) | 1,777 (1,440 to 2,600) |
| `hash`, 2 KiB | 3,551 (3,056 to 5,116) | 3,976 (2,963 to 4,570) | 2,984 (2,960 to 4,673) |
| `hash`, 3 KiB | 6,600 (4,898 to 7,358) | 4,541 (4,415 to 6,352) | 3,328 (3,308 to 3,717) |
| `hash`, 4 KiB | 6,214 (6,138 to 10,719) | 5,979 (5,915 to 7,684) | 3,381 (3,346 to 3,881) |
| `hash`, 16 KiB | 32,350 (24,716 to 37,028) | 24,708 (24,144 to 28,734) | 13,692 (13,357 to 15,419) |
| `hash`, 64 KiB | 134,212 (130,355 to 164,027) | 97,772 (96,052 to 128,816) | 53,648 (52,807 to 70,283) |
| `hash`, 1 MiB | 2,087,851 (1,586,107 to 2,889,761) | 1,586,967 (1,554,205 to 2,232,089) | 840,043 (825,360 to 924,031) |
| Output, 64 bytes | 103 (103 to 111) | 105 (100 to 136) | 108 (102 to 143) |
| Output, 1 KiB | 1,581 (1,562 to 2,295) | 2,071 (2,032 to 2,566) | 1,022 (774 to 1,081) |
| Output, 64 KiB | 100,675 (99,364 to 160,891) | 131,134 (128,687 to 146,509) | 64,845 (63,983 to 91,800) |
| 2 messages of 32 bytes | 191 (189 to 296) | 252 (249 to 320) | 312 (289 to 465) |
| 4 messages of 32 bytes | 376 (371 to 495) | 498 (490 to 681) | 312 (296 to 439) |
| 2 messages of 1,024 bytes | 2,958 (2,950 to 3,349) | 3,797 (3,742 to 4,690) | 3,287 (3,119 to 3,874) |
| 4 messages of 1,024 bytes | 5,980 (5,880 to 9,469) | 7,146 (5,847 to 8,837) | 3,223 (3,138 to 3,527) |
| 2 messages of 4,096 bytes | 12,292 (12,138 to 16,611) | 13,337 (11,864 to 23,886) | 13,334 (12,979 to 13,889) |
| 4 messages of 4,096 bytes | 29,656 (24,217 to 40,564) | 29,417 (24,124 to 40,088) | 13,456 (13,110 to 16,129) |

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
| `hash` | 64 bytes | 0.48 (0.47 to 0.54) | 0.74 (0.71 to 0.76) | 0.56 (0.49 to 0.70) |
| `hash` | 1 KiB | 0.67 (0.51 to 0.71) | 0.78 (0.75 to 0.81) | 0.70 (0.56 to 0.77) |
| `hash` | 4 KiB | 1.00 (0.99 to 1.01) | 1.00 (0.99 to 1.01) | 1.01 (1.00 to 1.01) |
| `hash` | 64 KiB | 0.96 (0.95 to 0.96) | 0.97 (0.96 to 0.99) | 0.96 (0.94 to 0.96) |
| `hash` | 1 MiB | 0.98 (0.96 to 1.00) | 0.99 (0.97 to 1.00) | 0.98 (0.97 to 0.99) |
| `hash` | 16 MiB | 0.99 (0.94 to 1.04) | 0.96 (0.87 to 1.02) | 0.97 (0.91 to 1.00) |
| `keyed_hash` | 64 bytes | 0.50 (0.49 to 0.60) | 0.74 (0.67 to 0.78) | 0.74 (0.56 to 0.79) |
| `keyed_hash` | 1 KiB | 0.65 (0.53 to 0.70) | 0.84 (0.79 to 0.87) | 0.69 (0.50 to 0.78) |
| `keyed_hash` | 4 KiB | 1.00 (0.99 to 1.01) | 1.00 (0.99 to 1.01) | 1.01 (1.00 to 1.02) |
| `keyed_hash` | 64 KiB | 0.96 (0.95 to 0.97) | 0.97 (0.96 to 0.99) | 0.95 (0.95 to 0.96) |
| `keyed_hash` | 1 MiB | 0.98 (0.96 to 1.00) | 0.99 (0.98 to 1.00) | 0.98 (0.97 to 0.99) |
| `keyed_hash` | 16 MiB | 0.98 (0.94 to 1.02) | 0.97 (0.89 to 1.04) | 0.96 (0.87 to 1.01) |
| `Hasher`, parts of 8 KiB | 64 bytes | 1.02 (1.00 to 1.05) | 0.96 (0.95 to 0.99) | 1.14 (1.12 to 1.19) |
| `Hasher`, parts of 8 KiB | 1 KiB | 1.00 (0.95 to 1.04) | 1.01 (0.98 to 1.03) | 1.01 (0.99 to 1.04) |
| `Hasher`, parts of 8 KiB | 4 KiB | 1.01 (1.00 to 1.02) | 1.00 (0.99 to 1.01) | 1.02 (1.01 to 1.03) |
| `Hasher`, parts of 8 KiB | 64 KiB | 0.98 (0.97 to 0.98) | 0.99 (0.98 to 0.99) | 0.98 (0.97 to 0.98) |
| `Hasher`, parts of 8 KiB | 1 MiB | 1.00 (0.98 to 1.02) | 1.00 (0.99 to 1.01) | 1.01 (0.99 to 1.02) |
| `Hasher`, parts of 8 KiB | 16 MiB | 1.01 (0.98 to 1.05) | 1.01 (0.96 to 1.06) | 1.00 (0.98 to 1.03) |
| `RecordHasher` | 64 bytes | 1.03 (0.99 to 1.07) | 1.02 (0.98 to 1.05) | 1.02 (1.00 to 1.05) |
| `RecordHasher` | 1 KiB | 0.68 (0.62 to 0.82) | 0.82 (0.66 to 0.86) | 0.93 (0.90 to 0.95) |
| `RecordHasher` | 4 KiB | 1.01 (1.00 to 1.02) | 1.01 (1.00 to 1.02) | 1.01 (1.01 to 1.02) |
| `RecordHasher` | 64 KiB | 0.96 (0.96 to 0.98) | 0.98 (0.98 to 0.99) | 0.96 (0.95 to 0.96) |
| `RecordHasher` | 1 MiB | 0.98 (0.95 to 1.00) | 0.98 (0.97 to 1.00) | 0.97 (0.96 to 0.99) |
| `RecordHasher` | 16 MiB | 0.99 (0.90 to 1.08) | 0.97 (0.86 to 1.04) | 0.93 (0.90 to 0.97) |
| `hash_xof` of 3 bytes | 64 bytes | 0.97 (0.94 to 1.01) | 1.00 (0.94 to 1.04) | 0.98 (0.93 to 1.07) |
| `hash_xof` of 3 bytes | 1 KiB | 0.23 (0.21 to 0.23) | 0.17 (0.17 to 0.18) | 0.21 (0.20 to 0.22) |
| `hash_xof` of 3 bytes | 4 KiB | 0.21 (0.20 to 0.23) | 0.17 (0.16 to 0.17) | 0.20 (0.20 to 0.21) |
| `hash_xof` of 3 bytes | 64 KiB | 0.22 (0.21 to 0.23) | 0.18 (0.17 to 0.19) | 0.21 (0.20 to 0.22) |
| `hash_xof` of 3 bytes | 1 MiB | 0.27 (0.23 to 0.30) | 0.20 (0.19 to 0.23) | 0.26 (0.23 to 0.29) |
| `hash_xof` of 3 bytes | 16 MiB | 0.33 (0.30 to 0.36) | 0.26 (0.24 to 0.29) | 0.38 (0.34 to 0.40) |
| `X86Avx2` | 64 bytes | 0.56 (0.52 to 0.69) | 0.97 (0.92 to 1.02) | 0.83 (0.77 to 0.86) |
| `X86Avx2` | 1 KiB | 0.50 (0.49 to 0.56) | 0.84 (0.78 to 0.86) | 0.78 (0.77 to 0.79) |
| `X86Avx2` | 4 KiB | 0.94 (0.92 to 0.95) | 0.89 (0.87 to 0.91) | 0.89 (0.87 to 0.91) |
| `X86Avx2` | 64 KiB | 0.95 (0.93 to 0.96) | 0.99 (0.98 to 1.00) | 0.95 (0.94 to 0.96) |
| `X86Avx2` | 1 MiB | 0.93 (0.92 to 0.94) | 0.97 (0.96 to 0.97) | 0.93 (0.92 to 0.95) |
| `X86Avx2` | 16 MiB | 0.94 (0.90 to 0.99) | 0.99 (0.89 to 1.07) | 0.90 (0.86 to 0.98) |
| `X86Sse2` | 64 bytes | 0.43 (0.41 to 0.58) | 0.98 (0.90 to 1.02) | 0.67 (0.64 to 0.68) |
| `X86Sse2` | 1 KiB | 0.58 (0.47 to 0.64) | 0.78 (0.75 to 0.79) | 0.69 (0.66 to 0.70) |
| `X86Sse2` | 4 KiB | 0.94 (0.92 to 0.95) | 0.98 (0.97 to 0.99) | 0.93 (0.92 to 0.94) |
| `X86Sse2` | 64 KiB | 0.97 (0.95 to 0.98) | 1.00 (0.99 to 1.00) | 0.94 (0.93 to 0.95) |
| `X86Sse2` | 1 MiB | 0.95 (0.94 to 0.97) | 0.99 (0.99 to 1.00) | 0.94 (0.94 to 0.95) |
| `X86Sse2` | 16 MiB | 0.95 (0.92 to 0.99) | 1.02 (0.97 to 1.06) | 0.95 (0.93 to 0.97) |
| `Portable` | 64 bytes | 0.95 (0.92 to 1.00) | 1.00 (0.97 to 1.06) | 0.95 (0.94 to 0.96) |
| `Portable` | 1 KiB | 1.01 (0.97 to 1.08) | 1.07 (1.04 to 1.09) | 1.00 (0.98 to 1.02) |
| `Portable` | 4 KiB | 1.01 (0.94 to 1.09) | 1.06 (1.04 to 1.09) | 1.02 (0.98 to 1.04) |
| `Portable` | 64 KiB | 1.01 (0.96 to 1.03) | 1.05 (0.99 to 1.09) | 1.00 (0.99 to 1.01) |
| `Portable` | 1 MiB | 1.00 (0.94 to 1.07) | 1.06 (1.02 to 1.10) | 0.99 (0.98 to 1.01) |
| `Portable` | 16 MiB | 1.01 (0.96 to 1.07) | 1.04 (0.96 to 1.11) | 1.00 (0.94 to 1.05) |

A batch in the same three builds:

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| 1 message | 32 each | 0.34 (0.30 to 0.37) | 0.29 (0.28 to 0.33) | 0.35 (0.30 to 0.37) |
| 1 message | 64 each | 0.35 (0.33 to 0.37) | 0.30 (0.29 to 0.32) | 0.35 (0.33 to 0.37) |
| 1 message | 200 each | 0.62 (0.59 to 0.65) | 0.48 (0.47 to 0.56) | 0.66 (0.65 to 0.67) |
| 1 message | 1,024 each | 0.83 (0.76 to 0.89) | 0.77 (0.72 to 0.80) | 0.81 (0.81 to 0.82) |
| 1 message | 4,096 each | 0.22 (0.20 to 0.23) | 0.21 (0.21 to 0.22) | 0.21 (0.21 to 0.22) |
| 2 messages | 32 each | 0.64 (0.57 to 0.68) | 0.55 (0.54 to 0.62) | 0.66 (0.64 to 0.67) |
| 2 messages | 64 each | 0.66 (0.61 to 0.71) | 0.56 (0.54 to 0.58) | 0.66 (0.62 to 0.68) |
| 2 messages | 200 each | 0.90 (0.87 to 0.95) | 0.94 (0.92 to 0.95) | 0.95 (0.94 to 0.97) |
| 2 messages | 1,024 each | 0.96 (0.94 to 0.97) | 0.98 (0.97 to 0.99) | 0.97 (0.96 to 0.98) |
| 2 messages | 4,096 each | 0.40 (0.38 to 0.44) | 0.42 (0.41 to 0.43) | 0.42 (0.42 to 0.44) |
| 4 messages | 32 each | 0.89 (0.86 to 0.95) | 1.01 (0.89 to 1.07) | 0.89 (0.87 to 0.96) |
| 4 messages | 64 each | 0.88 (0.86 to 0.89) | 1.03 (0.92 to 1.07) | 0.89 (0.88 to 0.91) |
| 4 messages | 200 each | 0.95 (0.92 to 0.98) | 0.93 (0.92 to 0.95) | 0.95 (0.93 to 0.97) |
| 4 messages | 1,024 each | 0.95 (0.92 to 0.97) | 0.98 (0.96 to 1.00) | 0.96 (0.95 to 0.97) |
| 4 messages | 4,096 each | 0.87 (0.80 to 0.88) | 0.84 (0.82 to 0.85) | 0.83 (0.82 to 0.84) |
| 8 messages | 32 each | 0.85 (0.81 to 0.88) | 0.89 (0.85 to 1.04) | 0.95 (0.88 to 0.96) |
| 8 messages | 64 each | 0.85 (0.79 to 0.88) | 1.04 (0.95 to 1.07) | 0.89 (0.86 to 0.94) |
| 8 messages | 200 each | 0.93 (0.88 to 0.96) | 0.93 (0.92 to 0.96) | 0.94 (0.93 to 0.95) |
| 8 messages | 1,024 each | 0.93 (0.88 to 0.97) | 0.96 (0.94 to 0.98) | 0.94 (0.93 to 0.95) |
| 8 messages | 4,096 each | 0.93 (0.90 to 0.96) | 0.94 (0.93 to 0.96) | 0.93 (0.93 to 0.94) |
| 16 messages | 32 each | 0.84 (0.77 to 0.89) | 1.00 (0.93 to 1.02) | 0.89 (0.86 to 0.94) |
| 16 messages | 64 each | 0.84 (0.77 to 0.88) | 0.88 (0.83 to 1.00) | 0.88 (0.86 to 0.89) |
| 16 messages | 200 each | 0.91 (0.87 to 0.94) | 0.94 (0.92 to 0.96) | 0.94 (0.93 to 0.96) |
| 16 messages | 1,024 each | 0.93 (0.89 to 0.95) | 0.94 (0.92 to 0.96) | 0.93 (0.92 to 0.94) |
| 16 messages | 4,096 each | 0.93 (0.89 to 0.95) | 0.94 (0.93 to 0.95) | 0.93 (0.92 to 0.94) |
| 64 messages | 32 each | 0.87 (0.81 to 0.90) | 0.98 (0.85 to 1.01) | 0.87 (0.85 to 0.90) |
| 64 messages | 64 each | 0.88 (0.79 to 0.92) | 0.99 (0.86 to 1.02) | 0.88 (0.87 to 0.90) |
| 64 messages | 200 each | 0.94 (0.88 to 0.96) | 0.93 (0.91 to 0.95) | 0.94 (0.93 to 0.95) |
| 64 messages | 1,024 each | 0.93 (0.89 to 0.95) | 0.94 (0.92 to 0.96) | 0.93 (0.93 to 0.94) |
| 64 messages | 4,096 each | 0.93 (0.88 to 1.00) | 0.93 (0.90 to 0.95) | 0.93 (0.92 to 0.93) |

Short messages, timed by a smaller program in 401 pairs:

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| `hash` | 0 | 0.82 (0.76 to 0.87) | 0.76 (0.69 to 0.81) | 0.55 (0.54 to 0.86) |
| `hash` | 1 | 0.74 (0.67 to 0.78) | 0.81 (0.79 to 0.83) | 0.48 (0.48 to 0.48) |
| `hash` | 16 | 0.82 (0.73 to 0.86) | 0.81 (0.69 to 0.83) | 0.56 (0.55 to 0.58) |
| `hash` | 31 | 0.73 (0.67 to 0.77) | 0.72 (0.57 to 0.80) | 0.48 (0.48 to 0.64) |
| `hash` | 40 | 0.72 (0.70 to 0.76) | 0.81 (0.79 to 0.82) | 0.68 (0.66 to 0.71) |
| `hash` | 63 | 0.74 (0.68 to 0.77) | 0.82 (0.79 to 0.83) | 0.48 (0.48 to 0.49) |
| `hash` | 64 | 0.75 (0.73 to 0.79) | 0.58 (0.57 to 0.74) | 0.50 (0.50 to 0.51) |
| `hash` | 65 | 0.83 (0.79 to 0.86) | 0.86 (0.69 to 0.93) | 0.52 (0.52 to 0.53) |
| `hash` | 200 | 0.82 (0.77 to 0.86) | 0.83 (0.68 to 0.91) | 0.50 (0.50 to 0.51) |
| `RecordHasher` | 0 | 1.00 (0.96 to 1.06) | 1.09 (1.02 to 1.11) | 1.06 (1.04 to 1.06) |
| `RecordHasher` | 1 | 1.01 (0.97 to 1.05) | 1.01 (1.00 to 1.04) | 1.05 (1.04 to 1.06) |
| `RecordHasher` | 16 | 0.99 (0.96 to 1.03) | 1.02 (1.00 to 1.04) | 1.03 (1.01 to 1.04) |
| `RecordHasher` | 31 | 1.00 (0.97 to 1.03) | 1.01 (0.99 to 1.02) | 1.02 (1.01 to 1.03) |
| `RecordHasher` | 40 | 1.01 (0.98 to 1.06) | 1.02 (1.01 to 1.05) | 1.03 (1.02 to 1.04) |
| `RecordHasher` | 63 | 0.99 (0.96 to 1.02) | 1.01 (0.99 to 1.02) | 1.01 (1.00 to 1.02) |
| `RecordHasher` | 64 | 1.00 (0.96 to 1.04) | 1.02 (0.99 to 1.05) | 1.01 (1.00 to 1.02) |
| `RecordHasher` | 65 | 1.00 (0.95 to 1.06) | 1.02 (0.98 to 1.07) | 1.03 (1.02 to 1.04) |
| `RecordHasher` | 200 | 1.00 (0.95 to 1.03) | 1.02 (0.97 to 1.08) | 1.02 (1.01 to 1.03) |
| `Portable` | 0 | 1.00 (0.98 to 1.02) | 1.06 (1.03 to 1.08) | 0.99 (0.98 to 1.00) |
| `Portable` | 1 | 0.99 (0.94 to 1.03) | 1.05 (1.01 to 1.07) | 1.00 (0.98 to 1.01) |
| `Portable` | 16 | 1.00 (0.96 to 1.05) | 1.02 (1.00 to 1.04) | 1.01 (1.00 to 1.01) |
| `Portable` | 31 | 1.01 (0.97 to 1.03) | 1.03 (1.01 to 1.05) | 1.00 (1.00 to 1.01) |
| `Portable` | 40 | 1.01 (0.99 to 1.03) | 1.03 (1.02 to 1.05) | 1.03 (1.02 to 1.04) |
| `Portable` | 63 | 1.03 (0.97 to 1.06) | 1.05 (1.03 to 1.07) | 1.01 (0.99 to 1.02) |
| `Portable` | 64 | 0.99 (0.96 to 1.01) | 1.00 (0.97 to 1.04) | 0.99 (0.99 to 1.00) |
| `Portable` | 65 | 1.02 (0.97 to 1.05) | 1.10 (1.07 to 1.13) | 1.04 (1.03 to 1.05) |
| `Portable` | 200 | 1.01 (0.96 to 1.06) | 1.07 (1.04 to 1.10) | 1.04 (1.03 to 1.04) |
| `hash_xof` of 3 bytes | 32 | 1.04 (1.01 to 1.08) | 1.02 (0.99 to 1.05) | 0.99 (0.97 to 1.02) |

Streams on a named path, in 201 pairs. Each makes a hasher, updates it once and
takes the digest:

| Path | Mode | Bytes | `Hasher`, `x86-64` | `Hasher`, `native` | `RecordHasher`, `x86-64` | `RecordHasher`, `native` |
| --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | Hash | 64 | 0.71 (0.70 to 0.77) | 0.86 (0.85 to 0.86) | 0.66 (0.66 to 0.67) | 0.94 (0.85 to 0.98) |
| `X86Avx512` | Hash | 4,096 | 0.98 (0.97 to 0.98) | 0.98 (0.97 to 0.99) | 0.97 (0.97 to 0.98) | 0.99 (0.98 to 1.00) |
| `X86Avx512` | Keyed | 64 | 0.73 (0.73 to 0.73) | 0.77 (0.77 to 0.78) | 0.68 (0.68 to 0.68) | 0.71 (0.71 to 0.87) |
| `X86Avx512` | Keyed | 4,096 | 0.99 (0.98 to 1.01) | 1.00 (0.99 to 1.02) | 0.98 (0.98 to 0.99) | 0.99 (0.98 to 1.00) |
| `X86Avx512` | Derivation | 64 | 0.72 (0.67 to 0.75) | 0.84 (0.69 to 0.91) | 0.62 (0.61 to 0.64) | 0.79 (0.70 to 0.81) |
| `X86Avx512` | Derivation | 4,096 | 0.96 (0.96 to 0.97) | 0.99 (0.96 to 1.00) | 0.96 (0.95 to 0.98) | 0.98 (0.96 to 0.99) |
| `X86Avx2` | Hash | 64 | 0.64 (0.64 to 0.77) | 0.78 (0.77 to 0.84) | 0.56 (0.56 to 0.60) | 0.69 (0.69 to 0.69) |
| `X86Avx2` | Hash | 4,096 | 0.94 (0.93 to 0.94) | 0.92 (0.91 to 0.92) | 0.92 (0.92 to 0.93) | 0.91 (0.90 to 0.92) |
| `X86Avx2` | Keyed | 64 | 0.66 (0.66 to 0.68) | 0.90 (0.89 to 0.92) | 0.58 (0.58 to 0.58) | 0.71 (0.71 to 0.71) |
| `X86Avx2` | Keyed | 4,096 | 0.94 (0.93 to 0.94) | 0.93 (0.92 to 0.93) | 0.94 (0.93 to 0.94) | 0.90 (0.90 to 0.92) |
| `X86Avx2` | Derivation | 64 | 0.58 (0.57 to 0.60) | 0.86 (0.83 to 0.89) | 0.52 (0.51 to 0.71) | 0.82 (0.64 to 0.85) |
| `X86Avx2` | Derivation | 4,096 | 0.92 (0.91 to 0.94) | 0.92 (0.91 to 0.92) | 0.91 (0.90 to 0.91) | 0.90 (0.89 to 0.91) |
| `X86Sse2` | Hash | 64 | 0.61 (0.61 to 0.65) | 0.85 (0.76 to 0.89) | 0.52 (0.52 to 0.52) | 0.74 (0.66 to 0.82) |
| `X86Sse2` | Hash | 4,096 | 0.94 (0.93 to 0.94) | 0.98 (0.97 to 1.00) | 0.94 (0.94 to 0.95) | 0.98 (0.97 to 1.00) |
| `X86Sse2` | Keyed | 64 | 0.63 (0.62 to 0.64) | 0.79 (0.75 to 0.86) | 0.56 (0.53 to 0.58) | 0.74 (0.68 to 0.81) |
| `X86Sse2` | Keyed | 4,096 | 0.95 (0.95 to 0.95) | 1.00 (0.99 to 1.01) | 0.95 (0.94 to 0.96) | 0.98 (0.98 to 0.99) |
| `X86Sse2` | Derivation | 64 | 0.55 (0.54 to 0.68) | 0.67 (0.66 to 0.70) | 0.48 (0.48 to 0.50) | 0.83 (0.81 to 0.85) |
| `X86Sse2` | Derivation | 4,096 | 0.92 (0.91 to 0.93) | 0.97 (0.96 to 0.98) | 0.92 (0.91 to 0.92) | 0.97 (0.96 to 0.98) |
| `Portable` | Hash | 64 | 0.88 (0.88 to 0.90) | 1.02 (1.02 to 1.03) | 0.98 (0.97 to 0.99) | 1.09 (1.06 to 1.10) |
| `Portable` | Hash | 4,096 | 1.02 (0.99 to 1.05) | 1.06 (1.05 to 1.10) | 1.02 (0.99 to 1.07) | 1.05 (1.04 to 1.06) |
| `Portable` | Keyed | 64 | 0.94 (0.92 to 0.95) | 1.03 (0.99 to 1.06) | 1.03 (1.02 to 1.03) | 1.12 (1.09 to 1.12) |
| `Portable` | Keyed | 4,096 | 1.03 (1.01 to 1.06) | 1.06 (1.04 to 1.09) | 1.02 (0.99 to 1.04) | 1.05 (1.03 to 1.08) |
| `Portable` | Derivation | 64 | 0.93 (0.92 to 0.95) | 1.04 (1.01 to 1.05) | 1.00 (0.99 to 1.00) | 1.05 (1.03 to 1.06) |
| `Portable` | Derivation | 4,096 | 1.02 (0.99 to 1.03) | 1.07 (1.05 to 1.11) | 1.01 (0.97 to 1.04) | 1.05 (1.04 to 1.06) |

Most rows are as fast as the source or faster. `hash` of 2, 3, 5, 8 and 16 KiB
and of 100,000 bytes takes 5 to 13 percent less. Output from 1 KiB on takes about
a fifth of the time, because its blocks run side by side. These rows are slower
beyond the spread:

- `Portable` takes 4 to 7 percent longer in the `native` build from 1 KiB on, 10
  percent at 65 bytes, 7 at 200 bytes and 4 to 6 at most lengths below 64. A hasher
  on that path takes 2 to 12 percent longer there, the most under a key with 64
  bytes. In the default build the rows are 0 to 3 percent longer, and in the fat
  build 3 to 4 percent at 40, 65 and 200 bytes. The source rotates in inline
  assembly on its portable path, and here that path is safe code. A trial with the
  instruction in its place removed the loss in the default build and only part of
  it in the `native` build. The rest there is not explained. A hypothesis is the
  barrier that keeps the compiler from using vectors, which sends four words
  through memory in each compression.
- A `Hasher` of 64 bytes takes 14 percent longer in the build with fat link-time
  optimization, and 1 percent in the smaller program with the same build. The
  place of the loops in the program makes that difference: with each operation in
  a loop of its own, the fat build ran it in 613 to 679 processor cycles,
  against 668 to 903 for the source.
- `RecordHasher` takes 9 percent longer for an empty message and 2 percent longer
  at 16 and 40 bytes in the `native` build, and 1 to 6 percent longer up to 200
  bytes in the fat build. With each operation in a loop of its own, the fat
  build ran it on 64 bytes in 370 to 447 processor cycles, against 369 to 458 for
  the source, with 1,360 against 1,312 instructions.
- `hash_xof` of 32 bytes takes 4 percent longer in the default build, which is
  5 ns, and making a `RecordHasher` 4 percent, which is 1 ns.
- `RecordHasher`, `Hasher` and `keyed_hash` on 4 KiB take 1 to 2 percent longer in
  one or two of the builds.

Fewer instructions are not always less time. On 4 KiB, `hash` runs 21 to 23
percent more instructions than the source, and `Hasher` and `RecordHasher` 10 to
12 percent more, in about the same number of cycles. For `hash` in the default
build that is 7,724 against 6,377 instructions and 6,206 against 6,248 cycles. Up
to 1 KiB the difference is greater, because the source hashes one chunk with an
AVX2 kernel: 15,252 against 7,438 instructions for 1 KiB, in 3,758 against 7,694
cycles. On 64 KiB `hash` runs 1 to 2 percent fewer.

The rows for 16 MiB do not fit the cache, and move with the use of memory by
other work.

### 64-bit Arm

These are medians in nanoseconds for one call, with the 95 percent interval that
the benchmark prints in brackets.

| Operation | 4 KiB | 8 KiB | 16 KiB | 64 KiB | 1 MiB | 16 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `Aarch64Neon` | 3,401 (3,401 to 3,403) | 6,729 (6,728 to 6,730) | 13,380 (13,370 to 13,380) | 53,270 (53,260 to 53,280) | 858,500 (858,200 to 858,900) | 13,760,000 (13,760,000 to 13,770,000) |
| `Portable` | 5,331 (5,330 to 5,332) | 10,730 (10,720 to 10,730) | 21,530 (21,530 to 21,540) | 86,390 (86,380 to 86,400) | 1,386,000 (1,386,000 to 1,387,000) | 22,150,000 (22,150,000 to 22,160,000) |

From 4 KiB on, the four lanes take 62 to 64 percent of the time of `Portable`.
Below that the lanes lose when they are mostly idle, and the crate does not use
them there. This is what decided the sizes:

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

One compression whose four quarter rounds share a NEON vector took more than
twice the time of `Portable`, so the crate has no such kernel:

| Bytes | One block in a vector | `Portable` |
| --- | --- | --- |
| 64 | 198.2 (198.2 to 198.4) | 84.0 (83.9 to 84.0) |
| 256 | 747.5 (747.3 to 747.7) | 332.7 (332.7 to 332.8) |
| 1,024 | 2,931 (2,931 to 2,932) | 1,281 (1,281 to 1,282) |

The machine is a hosted CI runner of the type `ubuntu-24.04-arm` with the image
`ubuntu24-arm64/20261213.212`, on one thread with rustc 1.103.0-nightly
(6f5af70d5) and the default build target. The log does not name the processor.
The three tables come from one run, before the lanes were kept from short
messages. The lanes themselves have not changed since. The times of the crate
with these sizes are not measured. The CI job `NEON kernels` compares the paths
and times them again on every change, with rows at 1,536, 2,560, 2,752, 3,072 and
5,120 bytes and at 192 bytes of output for the sizes at which a path changes.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3 and
rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the machine busy
during the runs, with a load of 17 to 48 on 32 hardware threads. That widens the
spread and moves single rows. Compare the rows of one build with each other,
not one build with the next. Repeat the measurement with the command below.

```sh
make bench CRATE=thin-rust-blake3
```

The benchmark uses `thin-rust-testkit`. It warms up for 100 ms and then times 25
batches of calls. It covers each path that the machine can run.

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
- Keyed hashing and key derivation overwrite what they hold on drop. That costs a
  hasher a few nanoseconds and the time to fill the bytes it has buffered.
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
