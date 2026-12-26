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
| `X86Avx512` | 87 (58 to 114) | 958 (852 to 1,499) | 2,027 (1,954 to 2,218) | 2,169 (2,083 to 2,997) | 2,581 (2,521 to 2,947) | 9,030 (8,946 to 10,644) | 160,085 (146,680 to 190,995) | 3,573,390 (3,102,854 to 7,005,730) |
| `X86Avx2` | 76 (55 to 123) | 1,113 (936 to 1,498) | 3,001 (2,920 to 3,583) | 3,171 (3,109 to 3,403) | 6,158 (5,958 to 6,753) | 23,288 (22,907 to 31,681) | 382,390 (366,490 to 437,253) | 7,485,281 (7,274,547 to 10,091,764) |
| `X86Sse2` | 66 (56 to 123) | 1,140 (993 to 1,689) | 3,040 (2,961 to 4,574) | 3,170 (2,931 to 3,310) | 11,973 (11,464 to 13,796) | 46,253 (45,637 to 54,164) | 807,969 (741,272 to 929,069) | 13,665,799 (12,167,783 to 19,464,510) |
| `Portable` | 67 (58 to 84) | 1,699 (1,127 to 1,980) | 3,169 (2,677 to 4,071) | 6,441 (5,677 to 8,154) | 23,827 (21,953 to 33,822) | 106,852 (90,271 to 131,949) | 1,431,451 (1,409,340 to 1,922,557) | 27,083,476 (22,903,009 to 38,070,863) |
| `hash` | 71 (57 to 118) | 1,528 (1,407 to 2,106) | 2,012 (1,956 to 2,575) | 2,258 (2,096 to 2,789) | 2,615 (2,524 to 3,346) | 9,236 (8,948 to 10,927) | 152,529 (147,150 to 185,710) | 3,328,986 (2,860,829 to 5,088,211) |
| `keyed_hash` | 65 (57 to 125) | 1,328 (1,264 to 1,573) | 2,055 (1,963 to 2,599) | 2,171 (2,091 to 3,375) | 2,635 (2,549 to 3,401) | 9,385 (8,957 to 11,028) | 149,712 (146,090 to 172,539) | 3,652,633 (2,997,152 to 8,254,953) |
| `Hasher`, one `update` | 147 (124 to 229) | 1,712 (1,373 to 2,278) | 2,136 (2,071 to 2,401) | 2,281 (2,207 to 3,055) | 2,679 (2,640 to 3,951) | 9,840 (9,357 to 12,357) | 151,465 (146,760 to 167,060) | 4,466,304 (3,522,726 to 7,303,100) |
| `RecordHasher`, one `update` | 100 (77 to 123) | 1,329 (1,295 to 1,893) | 2,045 (1,995 to 2,339) | 2,207 (2,128 to 2,436) | 3,904 (2,567 to 4,569) | 9,953 (9,354 to 11,410) | 155,297 (148,129 to 187,529) | 4,481,468 (3,363,732 to 7,985,986) |

A build for a newer processor changes the code of each path. These are the
medians of a build for the processor of the machine, `target-cpu=native`.

| Path | 64 bytes | 1 KiB | 2 KiB | 4 KiB | 16 KiB | 64 KiB | 1 MiB | 16 MiB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 58 | 1,173 | 2,178 | 2,136 | 2,635 | 9,627 | 155,744 | 2,912,574 |
| `X86Avx2` | 64 | 1,396 | 2,291 | 2,366 | 4,758 | 17,701 | 287,833 | 6,172,629 |
| `X86Sse2` | 65 | 1,116 | 2,251 | 3,621 | 8,846 | 34,589 | 564,944 | 9,552,331 |
| `Portable` | 69 | 1,132 | 3,574 | 6,055 | 28,749 | 101,423 | 1,500,834 | 28,334,491 |

The time of a kernel moves in steps. A message of 1,025 bytes costs AVX-512
about as much as one of 4 KiB.

The next table has output of any length, read from a finished hasher in the
default build.

| Path | 64 bytes | 128 bytes | 256 bytes | 1 KiB | 64 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `X86Avx512` | 96 (82 to 150) | 148 (145 to 165) | 162 (151 to 191) | 287 (268 to 352) | 18,170 (17,056 to 23,326) | 303,271 (268,783 to 400,807) |
| `X86Avx2` | 104 (81 to 132) | 177 (172 to 214) | 181 (177 to 219) | 404 (384 to 499) | 24,687 (24,122 to 28,444) | 435,678 (400,270 to 535,161) |
| `X86Sse2` | 95 (82 to 123) | 183 (174 to 221) | 187 (178 to 213) | 783 (726 to 1,064) | 45,013 (44,036 to 55,759) | 737,206 (715,080 to 816,824) |
| `Portable` | 108 (87 to 145) | 187 (167 to 267) | 382 (327 to 532) | 1,357 (1,270 to 1,924) | 85,724 (80,257 to 125,086) | 1,320,783 (1,282,946 to 1,492,801) |

### Batches

These are the times for 1 to 16 messages of one length, all together. A row
that names a path runs every group in its lanes. `hash_batch` chooses.

| Message | Path | 1 | 2 | 3 | 4 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 32 bytes | `X86Avx512` | 316 (256 to 349) | 203 (190 to 259) | 220 (179 to 280) | 330 (268 to 422) | 299 (279 to 428) | 344 (311 to 477) |
| 32 bytes | `X86Avx2` | 236 (228 to 256) | 199 (171 to 287) | 205 (171 to 238) | 266 (247 to 299) | 277 (273 to 366) | 556 (539 to 735) |
| 32 bytes | `X86Sse2` | 225 (219 to 294) | 205 (169 to 237) | 190 (173 to 268) | 245 (233 to 313) | 471 (450 to 589) | 929 (901 to 1,212) |
| 32 bytes | `Portable` | 98 (89 to 140) | 144 (124 to 197) | 182 (179 to 278) | 338 (331 to 499) | 749 (653 to 1,853) | 1,961 (1,744 to 2,321) |
| 32 bytes | `hash_batch` | 142 (96 to 184) | 141 (122 to 196) | 270 (197 to 302) | 281 (270 to 371) | 304 (291 to 419) | 330 (319 to 599) |
| 200 bytes | `X86Avx512` | 692 (648 to 814) | 489 (446 to 639) | 689 (657 to 820) | 713 (657 to 805) | 735 (675 to 838) | 707 (699 to 809) |
| 200 bytes | `X86Avx2` | 764 (751 to 915) | 653 (562 to 747) | 787 (756 to 1,062) | 773 (754 to 935) | 800 (783 to 970) | 1,629 (1,583 to 1,856) |
| 200 bytes | `X86Sse2` | 781 (705 to 906) | 561 (488 to 642) | 793 (726 to 902) | 788 (747 to 882) | 1,526 (1,474 to 1,805) | 3,422 (2,902 to 4,763) |
| 200 bytes | `Portable` | 362 (341 to 672) | 531 (482 to 745) | 1,044 (1,001 to 1,439) | 1,389 (1,332 to 2,023) | 3,009 (2,679 to 3,644) | 6,390 (5,306 to 9,645) |
| 200 bytes | `hash_batch` | 374 (331 to 526) | 530 (468 to 612) | 675 (657 to 742) | 726 (660 to 792) | 803 (690 to 1,342) | 829 (713 to 1,225) |
| 1,024 bytes | `X86Avx512` | 1,709 (1,579 to 2,134) | 1,680 (1,598 to 1,976) | 2,353 (2,218 to 2,587) | 2,511 (2,263 to 5,043) | 2,330 (2,231 to 2,732) | 2,416 (2,261 to 2,847) |
| 1,024 bytes | `X86Avx2` | 2,339 (1,962 to 3,245) | 2,244 (2,065 to 2,398) | 2,981 (2,877 to 3,517) | 2,867 (2,828 to 2,982) | 2,931 (2,794 to 3,773) | 5,718 (5,505 to 14,736) |
| 1,024 bytes | `X86Sse2` | 2,405 (1,998 to 3,773) | 2,235 (1,962 to 2,476) | 2,794 (2,715 to 3,294) | 2,932 (2,724 to 3,335) | 5,606 (5,429 to 11,066) | 10,965 (10,802 to 12,488) |
| 1,024 bytes | `Portable` | 1,320 (896 to 2,097) | 2,159 (1,910 to 2,974) | 4,158 (3,907 to 5,448) | 5,678 (5,232 to 7,870) | 10,923 (10,366 to 14,871) | 21,339 (20,720 to 34,787) |
| 1,024 bytes | `hash_batch` | 1,338 (972 to 1,506) | 1,742 (1,468 to 2,316) | 2,232 (2,211 to 2,818) | 2,342 (2,211 to 2,717) | 2,272 (2,234 to 2,980) | 2,323 (2,274 to 5,210) |
| 4,096 bytes | `X86Avx512` | 7,030 (6,512 to 10,225) | 7,182 (5,863 to 8,604) | 9,090 (8,987 to 10,021) | 9,121 (8,897 to 15,155) | 9,295 (9,016 to 25,239) | 9,314 (9,218 to 11,165) |
| 4,096 bytes | `X86Avx2` | 9,261 (8,393 to 11,484) | 8,582 (8,312 to 9,300) | 11,919 (11,710 to 12,748) | 11,943 (11,628 to 13,554) | 11,410 (11,266 to 12,458) | 23,749 (22,900 to 24,164) |
| 4,096 bytes | `X86Sse2` | 8,874 (8,324 to 10,573) | 8,387 (8,081 to 9,517) | 11,393 (11,277 to 13,036) | 12,470 (11,609 to 15,536) | 23,807 (22,629 to 29,340) | 45,571 (45,143 to 59,045) |
| 4,096 bytes | `Portable` | 4,691 (3,984 to 6,327) | 8,141 (7,621 to 13,533) | 17,086 (16,312 to 24,638) | 30,530 (21,657 to 35,768) | 49,490 (43,309 to 85,163) | 98,258 (86,710 to 144,262) |
| 4,096 bytes | `hash_batch` | 1,717 (1,428 to 2,093) | 3,061 (2,762 to 3,477) | 6,378 (6,266 to 7,420) | 8,654 (8,399 to 9,677) | 9,167 (9,095 to 10,156) | 9,334 (9,209 to 11,287) |

The same in the `native` build, medians alone.

| Message | Path | 1 | 2 | 3 | 4 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 32 bytes | `X86Avx512` | 273 | 227 | 204 | 281 | 349 | 335 |
| 32 bytes | `X86Avx2` | 204 | 146 | 154 | 213 | 245 | 540 |
| 32 bytes | `X86Sse2` | 194 | 167 | 171 | 197 | 452 | 879 |
| 32 bytes | `Portable` | 87 | 183 | 206 | 351 | 956 | 1,273 |
| 32 bytes | `hash_batch` | 89 | 131 | 222 | 313 | 367 | 326 |
| 200 bytes | `X86Avx512` | 677 | 515 | 579 | 748 | 808 | 709 |
| 200 bytes | `X86Avx2` | 570 | 471 | 433 | 609 | 657 | 1,282 |
| 200 bytes | `X86Sse2` | 629 | 442 | 474 | 616 | 1,225 | 2,442 |
| 200 bytes | `Portable` | 359 | 741 | 1,058 | 1,569 | 3,832 | 7,014 |
| 200 bytes | `hash_batch` | 354 | 515 | 734 | 763 | 734 | 868 |
| 1,024 bytes | `X86Avx512` | 2,377 | 1,747 | 2,304 | 2,313 | 2,435 | 2,441 |
| 1,024 bytes | `X86Avx2` | 2,107 | 1,489 | 2,757 | 2,094 | 2,216 | 4,640 |
| 1,024 bytes | `X86Sse2` | 2,145 | 1,787 | 2,075 | 2,118 | 4,135 | 8,349 |
| 1,024 bytes | `Portable` | 956 | 2,090 | 4,782 | 5,541 | 16,257 | 23,068 |
| 1,024 bytes | `hash_batch` | 1,060 | 1,713 | 2,251 | 2,363 | 2,461 | 2,556 |
| 4,096 bytes | `X86Avx512` | 7,336 | 7,760 | 9,535 | 9,579 | 9,938 | 9,662 |
| 4,096 bytes | `X86Avx2` | 6,633 | 6,768 | 8,508 | 8,777 | 8,960 | 18,284 |
| 4,096 bytes | `X86Sse2` | 6,439 | 6,231 | 8,598 | 8,947 | 17,746 | 34,625 |
| 4,096 bytes | `Portable` | 4,710 | 7,834 | 18,983 | 22,494 | 57,716 | 99,188 |
| 4,096 bytes | `hash_batch` | 1,695 | 3,395 | 6,529 | 8,653 | 10,219 | 10,515 |

A group of messages costs the lanes as much as its longest message, however few
there are. A message of more than one chunk also fills lanes alone. `hash_batch`
therefore takes the lanes when four times the cost of the messages alone is at
least seven times the blocks of the longest and four more. The cost alone is the
number of blocks, or 24 for a message of more than one chunk. That gives lanes
to three messages of one block, to two of four or sixteen blocks, and to five of
4 KiB.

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
| `hash`, 64 bytes | 99 (92 to 119) | 92 (91 to 112) | 101 (73 to 123) |
| `hash`, 1 KiB | 1,958 (1,646 to 2,482) | 1,936 (1,462 to 2,368) | 1,375 (1,030 to 1,920) |
| `hash`, 2 KiB | 3,168 (2,975 to 3,659) | 3,942 (3,908 to 4,399) | 3,159 (2,612 to 4,536) |
| `hash`, 3 KiB | 4,609 (4,489 to 5,516) | 4,706 (4,439 to 6,643) | 4,320 (2,320 to 4,632) |
| `hash`, 4 KiB | 6,517 (6,033 to 7,883) | 6,317 (5,943 to 8,916) | 4,951 (4,412 to 5,193) |
| `hash`, 16 KiB | 28,579 (24,623 to 48,713) | 25,533 (24,006 to 43,303) | 9,382 (9,167 to 10,801) |
| `hash`, 64 KiB | 122,016 (99,073 to 165,190) | 123,349 (75,108 to 170,205) | 38,111 (36,534 to 42,599) |
| `hash`, 1 MiB | 2,420,239 (1,596,693 to 4,410,881) | 1,358,738 (1,320,519 to 2,223,010) | 621,146 (569,937 to 965,094) |
| Output, 64 bytes | 110 (102 to 197) | 118 (86 to 177) | 103 (74 to 171) |
| Output, 1 KiB | 1,738 (1,548 to 2,434) | 1,553 (1,143 to 2,237) | 761 (556 to 993) |
| Output, 64 KiB | 104,714 (98,050 to 138,451) | 81,703 (77,008 to 130,843) | 44,166 (39,242 to 62,667) |
| 2 messages of 32 bytes | 196 (184 to 238) | 161 (147 to 201) | 287 (253 to 392) |
| 4 messages of 32 bytes | 373 (362 to 435) | 395 (286 to 531) | 298 (264 to 353) |
| 2 messages of 1,024 bytes | 3,351 (2,918 to 4,716) | 3,298 (2,221 to 5,160) | 2,719 (2,601 to 3,593) |
| 4 messages of 1,024 bytes | 7,864 (5,824 to 10,955) | 4,266 (3,888 to 5,151) | 2,859 (2,476 to 6,414) |
| 2 messages of 4,096 bytes | 16,115 (12,166 to 32,900) | 8,743 (8,163 to 10,408) | 12,331 (9,347 to 20,289) |
| 4 messages of 4,096 bytes | 36,291 (26,973 to 38,849) | 18,674 (17,136 to 26,889) | 11,081 (10,722 to 13,672) |

From 16 KiB on, `hash` with the kernel takes a third to a half of the time of the
portable path. Two messages gain less or lose, because half of the lanes are
idle.

### Against the source of the move

The source is the BLAKE3 module of PurRDF at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`. One program links both and times
them in 201 alternating pairs of batches, and in 1,001 for 16 MiB. This is the
median over the pairs of the time here divided by the time there, with the
quartiles in brackets, so less than one is faster here. The builds are release for `x86-64`, release for
`native`, and `x86-64` with fat link-time optimization in one codegen unit. Each
crate chooses its path, or runs the one that the row names.

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| `hash` | 64 bytes | 0.47 (0.47 to 0.48) | 0.52 (0.51 to 0.58) | 0.48 (0.48 to 0.50) |
| `hash` | 1 KiB | 0.49 (0.48 to 0.49) | 0.63 (0.59 to 0.77) | 0.49 (0.48 to 0.62) |
| `hash` | 4 KiB | 0.99 (0.99 to 1.00) | 0.99 (0.99 to 1.00) | 1.00 (0.98 to 1.01) |
| `hash` | 64 KiB | 0.96 (0.95 to 0.97) | 0.98 (0.97 to 0.99) | 0.96 (0.95 to 0.97) |
| `hash` | 1 MiB | 0.98 (0.97 to 0.99) | 0.99 (0.98 to 1.00) | 0.97 (0.96 to 0.99) |
| `hash` | 16 MiB | 0.79 (0.71 to 0.86) | 0.98 (0.94 to 1.00) | 0.92 (0.87 to 0.97) |
| `keyed_hash` | 64 bytes | 0.50 (0.49 to 0.73) | 0.53 (0.52 to 0.58) | 0.50 (0.50 to 0.52) |
| `keyed_hash` | 1 KiB | 0.49 (0.49 to 0.49) | 0.60 (0.59 to 0.79) | 0.51 (0.49 to 0.67) |
| `keyed_hash` | 4 KiB | 1.00 (0.99 to 1.01) | 0.99 (0.98 to 0.99) | 1.00 (0.99 to 1.01) |
| `keyed_hash` | 64 KiB | 0.96 (0.96 to 0.97) | 0.98 (0.97 to 0.99) | 0.96 (0.95 to 0.97) |
| `keyed_hash` | 1 MiB | 0.98 (0.97 to 0.99) | 0.99 (0.98 to 1.00) | 0.98 (0.96 to 0.99) |
| `keyed_hash` | 16 MiB | 0.83 (0.79 to 0.89) | 0.96 (0.91 to 1.01) | 0.95 (0.89 to 1.00) |
| `Hasher`, parts of 8 KiB | 64 bytes | 1.02 (1.01 to 1.02) | 1.00 (0.97 to 1.02) | 1.08 (1.06 to 1.10) |
| `Hasher`, parts of 8 KiB | 1 KiB | 1.00 (0.99 to 1.00) | 1.01 (1.00 to 1.03) | 1.01 (0.97 to 1.03) |
| `Hasher`, parts of 8 KiB | 4 KiB | 0.99 (0.98 to 1.00) | 1.00 (0.99 to 1.01) | 1.01 (1.00 to 1.03) |
| `Hasher`, parts of 8 KiB | 64 KiB | 0.97 (0.96 to 0.97) | 0.99 (0.98 to 0.99) | 0.98 (0.97 to 0.99) |
| `Hasher`, parts of 8 KiB | 1 MiB | 0.99 (0.99 to 1.00) | 0.99 (0.99 to 1.00) | 1.00 (0.98 to 1.01) |
| `Hasher`, parts of 8 KiB | 16 MiB | 1.03 (1.01 to 1.06) | 1.00 (0.96 to 1.04) | 0.99 (0.95 to 1.03) |
| `RecordHasher` | 64 bytes | 1.02 (1.02 to 1.03) | 1.04 (1.00 to 1.09) | 1.07 (1.04 to 1.10) |
| `RecordHasher` | 1 KiB | 0.61 (0.60 to 0.61) | 0.66 (0.62 to 0.76) | 0.61 (0.61 to 0.65) |
| `RecordHasher` | 4 KiB | 1.00 (1.00 to 1.01) | 1.01 (1.00 to 1.01) | 1.01 (1.00 to 1.02) |
| `RecordHasher` | 64 KiB | 0.96 (0.96 to 0.97) | 0.98 (0.98 to 0.99) | 0.96 (0.94 to 0.96) |
| `RecordHasher` | 1 MiB | 0.97 (0.97 to 0.98) | 0.99 (0.98 to 1.00) | 0.97 (0.95 to 1.00) |
| `RecordHasher` | 16 MiB | 0.88 (0.81 to 0.96) | 0.96 (0.90 to 1.01) | 0.91 (0.84 to 0.97) |
| `hash_xof` of 3 bytes | 64 bytes | 0.97 (0.96 to 0.97) | 0.99 (0.97 to 1.00) | 0.98 (0.96 to 0.99) |
| `hash_xof` of 3 bytes | 1 KiB | 0.23 (0.23 to 0.23) | 0.20 (0.18 to 0.20) | 0.23 (0.23 to 0.23) |
| `hash_xof` of 3 bytes | 4 KiB | 0.23 (0.20 to 0.23) | 0.19 (0.19 to 0.20) | 0.22 (0.21 to 0.23) |
| `hash_xof` of 3 bytes | 64 KiB | 0.23 (0.22 to 0.23) | 0.19 (0.18 to 0.19) | 0.22 (0.20 to 0.23) |
| `hash_xof` of 3 bytes | 1 MiB | 0.23 (0.21 to 0.23) | 0.19 (0.19 to 0.19) | 0.23 (0.22 to 0.23) |
| `hash_xof` of 3 bytes | 16 MiB | 0.34 (0.32 to 0.37) | 0.23 (0.23 to 0.23) | 0.32 (0.30 to 0.33) |
| `X86Avx2` | 64 bytes | 0.52 (0.52 to 0.52) | 0.91 (0.76 to 1.00) | 0.53 (0.52 to 0.58) |
| `X86Avx2` | 1 KiB | 0.48 (0.48 to 0.49) | 0.59 (0.59 to 0.77) | 0.49 (0.48 to 0.52) |
| `X86Avx2` | 4 KiB | 0.93 (0.93 to 0.94) | 0.91 (0.90 to 0.92) | 0.93 (0.92 to 0.95) |
| `X86Avx2` | 64 KiB | 0.95 (0.94 to 0.95) | 0.98 (0.97 to 0.98) | 0.95 (0.95 to 0.96) |
| `X86Avx2` | 1 MiB | 1.06 (1.06 to 1.07) | 0.97 (0.96 to 0.97) | 0.94 (0.93 to 0.95) |
| `X86Avx2` | 16 MiB | 0.89 (0.84 to 0.93) | 0.98 (0.96 to 1.00) | 0.94 (0.88 to 0.99) |
| `X86Sse2` | 64 bytes | 0.41 (0.41 to 0.41) | 0.81 (0.70 to 0.93) | 0.41 (0.41 to 0.46) |
| `X86Sse2` | 1 KiB | 0.43 (0.43 to 0.44) | 0.58 (0.57 to 0.74) | 0.43 (0.43 to 0.47) |
| `X86Sse2` | 4 KiB | 0.93 (0.92 to 0.94) | 0.98 (0.97 to 0.99) | 0.93 (0.92 to 0.94) |
| `X86Sse2` | 64 KiB | 0.97 (0.96 to 0.97) | 1.00 (1.00 to 1.00) | 0.96 (0.95 to 0.97) |
| `X86Sse2` | 1 MiB | 0.97 (0.96 to 0.97) | 1.00 (1.00 to 1.00) | 0.96 (0.95 to 0.97) |
| `X86Sse2` | 16 MiB | 0.97 (0.96 to 0.98) | 1.00 (0.99 to 1.01) | 0.96 (0.95 to 0.98) |
| `Portable` | 64 bytes | 0.95 (0.95 to 0.96) | 0.99 (0.98 to 1.00) | 0.95 (0.94 to 0.98) |
| `Portable` | 1 KiB | 1.02 (1.02 to 1.03) | 1.04 (1.03 to 1.06) | 1.02 (0.97 to 1.06) |
| `Portable` | 4 KiB | 1.02 (1.00 to 1.04) | 1.05 (1.03 to 1.07) | 1.02 (0.98 to 1.05) |
| `Portable` | 64 KiB | 1.02 (1.01 to 1.04) | 1.04 (1.04 to 1.06) | 1.02 (0.99 to 1.04) |
| `Portable` | 1 MiB | 1.02 (1.01 to 1.02) | 1.05 (1.03 to 1.07) | 1.02 (1.00 to 1.03) |
| `Portable` | 16 MiB | 1.02 (0.98 to 1.06) | 1.05 (1.01 to 1.10) | 1.02 (0.99 to 1.05) |

A batch in the same three builds:

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| 1 message | 32 each | 0.30 (0.30 to 0.31) | 0.29 (0.28 to 0.32) | 0.29 (0.29 to 0.30) |
| 1 message | 64 each | 0.30 (0.30 to 0.32) | 0.30 (0.29 to 0.32) | 0.29 (0.29 to 0.30) |
| 1 message | 200 each | 0.61 (0.49 to 0.67) | 0.47 (0.47 to 0.48) | 0.49 (0.48 to 0.53) |
| 1 message | 1,024 each | 0.56 (0.56 to 0.56) | 0.54 (0.53 to 0.54) | 0.57 (0.56 to 0.60) |
| 1 message | 4,096 each | 0.22 (0.22 to 0.23) | 0.22 (0.21 to 0.22) | 0.23 (0.22 to 0.23) |
| 2 messages | 32 each | 0.57 (0.56 to 0.65) | 0.53 (0.53 to 0.54) | 0.56 (0.55 to 0.56) |
| 2 messages | 64 each | 0.56 (0.55 to 0.59) | 0.54 (0.54 to 0.61) | 0.55 (0.54 to 0.56) |
| 2 messages | 200 each | 0.93 (0.92 to 0.94) | 0.93 (0.93 to 0.94) | 0.97 (0.95 to 0.98) |
| 2 messages | 1,024 each | 0.95 (0.94 to 0.95) | 0.95 (0.94 to 0.95) | 0.96 (0.95 to 0.97) |
| 2 messages | 4,096 each | 0.44 (0.44 to 0.45) | 0.43 (0.43 to 0.43) | 0.44 (0.44 to 0.45) |
| 4 messages | 32 each | 0.86 (0.85 to 0.89) | 0.85 (0.84 to 0.85) | 0.95 (0.94 to 0.95) |
| 4 messages | 64 each | 0.84 (0.84 to 0.86) | 0.84 (0.83 to 0.85) | 0.95 (0.93 to 0.95) |
| 4 messages | 200 each | 0.90 (0.90 to 0.91) | 0.92 (0.91 to 0.92) | 0.97 (0.96 to 0.99) |
| 4 messages | 1,024 each | 0.94 (0.93 to 0.94) | 0.94 (0.94 to 0.95) | 0.96 (0.95 to 0.98) |
| 4 messages | 4,096 each | 0.87 (0.87 to 0.88) | 0.85 (0.85 to 0.86) | 0.88 (0.87 to 0.88) |
| 8 messages | 32 each | 0.85 (0.85 to 0.86) | 0.87 (0.86 to 0.88) | 0.95 (0.94 to 0.95) |
| 8 messages | 64 each | 0.85 (0.84 to 0.88) | 0.86 (0.85 to 0.87) | 0.95 (0.93 to 0.96) |
| 8 messages | 200 each | 0.89 (0.88 to 0.91) | 0.92 (0.90 to 0.92) | 0.97 (0.95 to 0.99) |
| 8 messages | 1,024 each | 0.93 (0.92 to 0.94) | 0.93 (0.92 to 0.93) | 0.94 (0.93 to 0.95) |
| 8 messages | 4,096 each | 0.93 (0.92 to 0.94) | 0.94 (0.92 to 0.95) | 0.94 (0.93 to 0.94) |
| 16 messages | 32 each | 0.97 (0.96 to 0.98) | 0.84 (0.82 to 0.87) | 0.91 (0.88 to 0.93) |
| 16 messages | 64 each | 0.96 (0.96 to 0.97) | 0.83 (0.82 to 0.84) | 0.92 (0.91 to 0.93) |
| 16 messages | 200 each | 0.94 (0.93 to 0.95) | 0.90 (0.89 to 0.91) | 0.96 (0.95 to 0.98) |
| 16 messages | 1,024 each | 0.92 (0.91 to 0.93) | 0.91 (0.91 to 0.92) | 0.94 (0.92 to 0.95) |
| 16 messages | 4,096 each | 0.93 (0.93 to 0.94) | 0.92 (0.91 to 0.94) | 0.93 (0.92 to 0.94) |
| 64 messages | 32 each | 0.99 (0.96 to 1.01) | 0.85 (0.84 to 0.87) | 0.93 (0.91 to 0.95) |
| 64 messages | 64 each | 1.00 (0.98 to 1.03) | 0.84 (0.83 to 0.85) | 0.92 (0.91 to 0.93) |
| 64 messages | 200 each | 0.96 (0.95 to 0.97) | 0.91 (0.90 to 0.91) | 0.96 (0.94 to 0.99) |
| 64 messages | 1,024 each | 0.93 (0.92 to 0.94) | 0.92 (0.91 to 0.92) | 0.93 (0.92 to 0.95) |
| 64 messages | 4,096 each | 0.93 (0.93 to 0.94) | 0.92 (0.91 to 0.93) | 0.93 (0.92 to 0.94) |

Short messages, timed by a smaller program in 401 pairs:

| Operation | Bytes | `x86-64` | `native` | `x86-64`, fat LTO |
| --- | --- | --- | --- | --- |
| `hash` | 0 | 1.01 (1.00 to 1.02) | 1.08 (1.05 to 1.10) | 1.01 (1.00 to 1.03) |
| `hash` | 1 | 1.01 (1.00 to 1.03) | 1.02 (1.01 to 1.04) | 1.01 (0.99 to 1.02) |
| `hash` | 16 | 1.03 (0.99 to 1.06) | 1.03 (1.01 to 1.05) | 1.01 (1.00 to 1.02) |
| `hash` | 31 | 1.02 (1.01 to 1.03) | 1.00 (0.97 to 1.03) | 1.00 (0.99 to 1.02) |
| `hash` | 40 | 1.02 (1.01 to 1.03) | 1.00 (0.99 to 1.01) | 1.02 (1.01 to 1.04) |
| `hash` | 63 | 1.02 (1.01 to 1.03) | 1.01 (0.99 to 1.03) | 1.03 (1.01 to 1.06) |
| `hash` | 65 | 1.02 (1.01 to 1.03) | 1.03 (1.01 to 1.03) | 1.01 (1.00 to 1.03) |
| `hash` | 200 | 1.01 (1.00 to 1.02) | 1.02 (1.01 to 1.03) | 1.00 (1.00 to 1.01) |
| `RecordHasher` | 0 | 0.98 (0.97 to 0.99) | 1.09 (1.04 to 1.11) | 1.04 (1.02 to 1.06) |
| `RecordHasher` | 1 | 0.90 (0.89 to 0.95) | 0.98 (0.97 to 1.00) | 1.04 (1.03 to 1.06) |
| `RecordHasher` | 16 | 0.97 (0.95 to 0.99) | 1.00 (0.98 to 1.02) | 1.03 (1.00 to 1.05) |
| `RecordHasher` | 31 | 0.93 (0.92 to 0.94) | 0.98 (0.97 to 1.01) | 1.03 (1.02 to 1.04) |
| `RecordHasher` | 40 | 0.94 (0.94 to 0.95) | 1.02 (1.00 to 1.03) | 1.04 (1.02 to 1.06) |
| `RecordHasher` | 63 | 0.93 (0.92 to 0.94) | 0.99 (0.96 to 1.01) | 1.03 (1.00 to 1.05) |
| `RecordHasher` | 65 | 0.96 (0.95 to 0.97) | 1.01 (0.99 to 1.03) | 1.03 (1.02 to 1.04) |
| `RecordHasher` | 200 | 1.00 (0.99 to 1.01) | 1.01 (1.00 to 1.02) | 1.02 (1.01 to 1.02) |
| `Portable` | 0 | 0.99 (0.97 to 1.00) | 1.04 (1.03 to 1.06) | 1.00 (0.98 to 1.01) |
| `Portable` | 1 | 0.99 (0.98 to 1.01) | 1.01 (1.00 to 1.04) | 0.98 (0.95 to 1.01) |
| `Portable` | 16 | 1.03 (1.00 to 1.05) | 1.01 (1.00 to 1.03) | 1.00 (0.98 to 1.02) |
| `Portable` | 31 | 1.02 (1.01 to 1.04) | 1.02 (1.00 to 1.04) | 1.00 (0.99 to 1.02) |
| `Portable` | 40 | 1.02 (1.00 to 1.03) | 1.02 (1.01 to 1.04) | 1.04 (1.03 to 1.05) |
| `Portable` | 63 | 1.02 (1.02 to 1.03) | 1.04 (1.02 to 1.06) | 1.01 (0.98 to 1.04) |
| `Portable` | 65 | 1.04 (1.01 to 1.06) | 1.08 (1.06 to 1.09) | 1.04 (1.02 to 1.06) |
| `Portable` | 200 | 1.04 (1.03 to 1.05) | 1.06 (1.05 to 1.07) | 1.04 (1.03 to 1.04) |
| `hash_xof` of 3 bytes | 32 | 1.00 (0.98 to 1.02) | 1.00 (0.97 to 1.02) | 1.01 (0.99 to 1.03) |

Most rows are as fast as the source or faster. `hash` of 2, 3, 5, 8 and 16 KiB
and of 100,000 bytes takes 3 to 12 percent less. Output from 1 KiB on takes about
a fifth of the time, because its blocks run side by side. These rows are slower
beyond the spread:

- `Portable` takes about 2 percent longer from 1 KiB on, and 4 to 5 percent in
  the `native` build. The source rotates in inline assembly on its portable path.
  Here that path is safe code, and the paths of x86-64 use the instruction.
- A `Hasher` or `RecordHasher` of 64 bytes takes 2 percent longer in the default
  build. In the fat build it takes 7 to 8 percent longer in this program, and 3
  to 4 percent in the smaller one. That is the place of the loops in the program.
  With each operation in a loop of its own, the fat build ran a `RecordHasher` of
  64 bytes in 393 to 426 processor cycles, against 414 to 423 for the source. A
  `Hasher` took 633 to 648 cycles, against 642 to 724. The instructions here are
  4 percent more, 1,360 against 1,312 for a `RecordHasher`.
- A message shorter than 64 bytes takes up to 3 percent longer, which is 1 to
  2 ns. An empty message takes 8 percent longer in the `native` build. The last
  block is read in quarters here, for the sake of the vector paths.
- A `Hasher` that takes 16 MiB in parts takes 2 to 3 percent longer in the
  default build. It takes the same steps as the source and 1 percent more
  instructions. Four counts of the cycles span 1.34 to 1.62 billion here and
  1.39 to 1.61 there, for 100 messages.
- `X86Avx2` on 1 MiB in the default build is a figure of one process. Five more
  processes gave 0.93 to 0.97.

The rows for 16 MiB do not fit the cache, and move with the use of memory by
other work.

### 64-bit Arm

The kernel for NEON is not measured. It has two parts: the four lanes, and a
single compression whose four quarter rounds share a vector. The CI job
`NEON kernels` compares both with the portable path and times them on every
change. Its figures decide what stays:

| Part | Rows that decide | It stays if |
| --- | --- | --- |
| Lanes | `aarch64-neon` against `portable` at 2 KiB and more, `output` at 128 bytes and more, batches of 4 | It is faster beyond the spread |
| Single compression | `aarch64-neon` against `portable` at 64 bytes and 1 KiB | It is faster beyond the spread at both |

Without the single compression the path uses the portable one.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3 and
rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the machine busy
during the runs, with a load of 17 to 24 on 32 hardware threads. That widens the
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
