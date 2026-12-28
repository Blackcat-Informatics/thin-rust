<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-sha2`

The cost of a digest is one compression for each block of the padded
message: 64 bytes for SHA-224 and SHA-256, 128 bytes for SHA-384 and
SHA-512. See the [README](README.md) for the items.

## Resources

Hash short multipart records with a reusable `Sha256Batch`. Budget just over 8
KiB of inline storage. Single streams need one partial block.

## Automatic

- SHA-224 and SHA-256 run on the SHA extensions of x86-64 or the SHA2
  instructions of 64-bit Arm. SHA-384 and SHA-512 run on an AVX-512 message
  schedule or the SHA512 instructions of 64-bit Arm. The standard library
  detects the features once, and each later call reads its stored answer.
- Whole blocks are read where they lie. `digest` builds the last one or two
  blocks on the stack, and `update` copies only what does not fill a block.
- A batch weighs its messages when it is emptied. It hashes them in parallel
  when enough of them share the work, and one after the other otherwise.

## Opt-in

- Hash a message that you hold whole with one call of `digest`.
- For independent borrowed slices use `Sha256::digest_many`. For messages
  arriving in parts, reuse a `Sha256Batch`. Its `is_parallel` query reports
  capability. Each group uses the total and longest padded block counts
  to decide whether to run in parallel.
- Call `finalize_reset_array` for a fixed array or
  `Digest::try_finalize_reset` for a checked destination. Both keep the
  selected path and begin the next message with a clear partial block.
- Clone a hasher that has absorbed a common prefix, in place of hashing the
  prefix again.
- Without the `std` feature, state the processor features in the build
  target, such as `-C target-feature=+sha,+sse4.1,+ssse3` for x86-64 or
  `-C target-feature=+sha2` for 64-bit Arm. `x86-64-v4` does not enable
  `sha`.
- Choose the digest by its cost where the format leaves the choice open. On
  the machine below SHA-256 takes about half the time of SHA-512 or less with
  processor instructions, and SHA-512 is the faster one on the portable path
  from 64 bytes on.

## Maximum throughput

These are medians in nanoseconds for one call, with the least and the
greatest of 25 batches in brackets. The build is release for the default
`x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Operation | 32 bytes | 64 bytes | 256 bytes | 1 KiB | 8 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| SHA-256, `X86Sha` | 70 (66 to 83) | 109 (106 to 159) | 241 (238 to 361) | 773 (754 to 876) | 5,747 (5,684 to 9,124) | 730,972 (724,668 to 804,323) |
| SHA-256, portable | 240 (233 to 370) | 482 (462 to 690) | 1,160 (1,114 to 1,635) | 3,889 (3,746 to 6,476) | 28,768 (28,303 to 48,100) | 3,751,570 (3,595,174 to 5,815,666) |
| `Sha256::digest` | 66 (66 to 68) | 110 (107 to 136) | 240 (234 to 302) | 810 (768 to 1,039) | 5,769 (5,683 to 6,462) | 760,198 (723,366 to 983,912) |
| `Sha256`, one `update` | 76 (76 to 81) | 130 (126 to 159) | 267 (257 to 527) | 792 (786 to 848) | 5,758 (5,709 to 6,000) | 739,135 (724,541 to 892,264) |
| SHA-512, `X86Avx512Vl` | 205 (190 to 354) | 198 (190 to 306) | 566 (538 to 960) | 1,860 (1,570 to 2,294) | 11,444 (11,165 to 15,223) | 1,868,440 (1,466,444 to 2,167,022) |
| SHA-512, portable | 318 (297 to 413) | 354 (298 to 597) | 941 (861 to 1,405) | 2,634 (2,535 to 4,604) | 18,868 (18,157 to 29,031) | 2,951,494 (2,279,584 to 3,570,630) |
| `Sha512::digest` | 206 (190 to 323) | 273 (255 to 312) | 576 (533 to 894) | 1,735 (1,571 to 2,303) | 12,187 (11,188 to 16,969) | 1,907,887 (1,388,952 to 2,763,262) |
| `Sha512`, one `update` | 218 (202 to 407) | 264 (231 to 343) | 574 (559 to 798) | 1,764 (1,591 to 2,453) | 11,669 (11,205 to 15,492) | 1,875,573 (1,427,968 to 2,796,343) |

The next table has the time to fill a batch with messages of one length and
empty it, in the same build and the same form. With their padding the messages
take one, two and eight blocks.

| Message | Path | 1 | 2 | 4 | 5 | 6 | 7 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 55 bytes | `X86Avx512` | 323 (298 to 523) | 244 (217 to 455) | 254 (210 to 363) | 274 (232 to 366) | 284 (253 to 459) | 267 (252 to 431) | 284 (216 to 403) | 350 (291 to 425) |
| 55 bytes | `Serial` | 114 (92 to 145) | 120 (102 to 145) | 230 (177 to 274) | 295 (229 to 390) | 346 (284 to 485) | 375 (338 to 473) | 393 (350 to 614) | 751 (684 to 875) |
| 55 bytes | `Portable` | 321 (222 to 415) | 424 (358 to 799) | 726 (629 to 1,087) | 1,393 (1,089 to 2,003) | 1,594 (921 to 2,242) | 1,794 (1,344 to 2,177) | 1,877 (1,365 to 2,296) | 2,917 (2,433 to 4,020) |
| 55 bytes | `finish_reset` | 94 (72 to 109) | 145 (127 to 197) | 233 (209 to 302) | 309 (270 to 416) | 273 (254 to 360) | 290 (237 to 347) | 257 (224 to 399) | 382 (278 to 496) |
| 119 bytes | `X86Avx512` | 430 (406 to 510) | 387 (354 to 794) | 400 (376 to 474) | 396 (384 to 508) | 447 (368 to 502) | 410 (394 to 513) | 477 (419 to 578) | 639 (546 to 843) |
| 119 bytes | `Serial` | 98 (87 to 118) | 186 (158 to 289) | 384 (311 to 536) | 405 (344 to 552) | 506 (447 to 631) | 534 (514 to 652) | 715 (630 to 913) | 1,491 (1,133 to 2,235) |
| 119 bytes | `Portable` | 396 (328 to 594) | 731 (625 to 918) | 1,393 (1,296 to 2,298) | 1,745 (1,631 to 2,835) | 2,294 (1,847 to 3,400) | 2,715 (2,260 to 3,940) | 4,201 (3,225 to 5,616) | 10,585 (7,485 to 12,023) |
| 119 bytes | `finish_reset` | 116 (96 to 246) | 202 (166 to 242) | 354 (336 to 574) | 403 (376 to 514) | 453 (396 to 539) | 548 (469 to 742) | 514 (444 to 621) | 772 (667 to 1,020) |
| 503 bytes | `X86Avx512` | 2,162 (2,135 to 2,892) | 2,174 (2,109 to 2,833) | 2,149 (2,097 to 2,619) | 2,107 (2,090 to 2,522) | 2,293 (2,147 to 2,926) | 2,230 (2,154 to 2,299) | 2,230 (2,159 to 2,370) | 2,501 (2,243 to 3,224) |
| 503 bytes | `Serial` | 429 (422 to 468) | 794 (773 to 859) | 1,559 (1,510 to 1,627) | 1,895 (1,858 to 2,388) | 2,366 (2,231 to 2,792) | 2,717 (2,640 to 3,529) | 3,160 (3,015 to 3,628) | 6,201 (6,134 to 9,420) |
| 503 bytes | `Portable` | 1,865 (1,834 to 2,908) | 4,964 (3,638 to 5,795) | 9,071 (7,117 to 11,092) | 9,158 (8,884 to 14,384) | 10,697 (10,509 to 15,674) | 13,578 (12,402 to 25,303) | 20,071 (14,359 to 27,640) | 36,218 (29,160 to 59,976) |
| 503 bytes | `finish_reset` | 461 (449 to 634) | 839 (802 to 1,032) | 1,553 (1,514 to 1,657) | 1,941 (1,905 to 2,271) | 2,184 (2,130 to 2,732) | 2,197 (2,166 to 2,367) | 2,261 (2,169 to 2,906) | 2,405 (2,325 to 3,282) |

A parallel path costs about the same for one message as for sixteen, so the
number of messages decides. In this build the parallel path wins from six
messages on at each length, and at four it loses. `finish_reset` takes it when
the blocks of all messages number at least six times those of the longest.
Where SHA-256 has no processor instructions, twice is enough.

A build for a newer processor changes the code of each path. These are the
medians in nanoseconds for one message in such builds on the same machine.
`native` is the build for its own processor.

| `target-cpu` | Input | SHA-256 portable | `X86Sha` | SHA-512 portable | `X86Avx512Vl` |
| --- | --- | --- | --- | --- | --- |
| `x86-64-v3` | 64 bytes | 523 | 86 | 302 | 200 |
| `x86-64-v3` | 1 KiB | 4,305 | 922 | 2,649 | 1,772 |
| `x86-64-v3` | 1 MiB | 4,481,429 | 734,412 | 2,287,013 | 1,644,187 |
| `x86-64-v4` | 64 bytes | 633 | 82 | 297 | 195 |
| `x86-64-v4` | 1 KiB | 3,889 | 727 | 2,560 | 1,622 |
| `x86-64-v4` | 1 MiB | 4,493,929 | 722,399 | 2,422,019 | 1,859,088 |
| `native` | 64 bytes | 588 | 88 | 356 | 288 |
| `native` | 1 KiB | 4,250 | 732 | 2,553 | 1,626 |
| `native` | 1 MiB | 4,865,598 | 733,726 | 2,426,244 | 1,642,447 |

The serial path of a batch is faster in these builds, which all have AVX in the
build target. The next table has their batches, with the least and the greatest
time in brackets.

| `target-cpu` | Message | Path | 6 | 7 | 8 | 16 |
| --- | --- | --- | --- | --- | --- | --- |
| `x86-64-v3` | 55 bytes | `X86Avx512` | 281 (215 to 326) | 286 (227 to 376) | 273 (221 to 314) | 359 (300 to 403) |
| `x86-64-v3` | 55 bytes | `Serial` | 256 (239 to 373) | 238 (211 to 304) | 319 (278 to 354) | 513 (456 to 686) |
| `x86-64-v3` | 119 bytes | `X86Avx512` | 462 (400 to 625) | 444 (415 to 508) | 475 (422 to 581) | 552 (520 to 641) |
| `x86-64-v3` | 119 bytes | `Serial` | 508 (488 to 663) | 430 (416 to 520) | 546 (525 to 747) | 970 (855 to 1,093) |
| `x86-64-v3` | 503 bytes | `X86Avx512` | 2,166 (2,127 to 2,294) | 2,145 (2,105 to 2,500) | 2,407 (2,188 to 2,901) | 2,239 (2,229 to 2,343) |
| `x86-64-v3` | 503 bytes | `Serial` | 2,052 (1,992 to 2,691) | 2,297 (2,282 to 2,397) | 3,514 (3,490 to 3,684) | 5,278 (5,256 to 5,627) |
| `x86-64-v4` | 55 bytes | `X86Avx512` | 359 (331 to 452) | 378 (340 to 481) | 394 (350 to 550) | 425 (387 to 675) |
| `x86-64-v4` | 55 bytes | `Serial` | 326 (279 to 342) | 376 (314 to 443) | 371 (356 to 462) | 822 (672 to 872) |
| `x86-64-v4` | 119 bytes | `X86Avx512` | 634 (593 to 850) | 602 (588 to 864) | 625 (595 to 1,019) | 950 (649 to 963) |
| `x86-64-v4` | 119 bytes | `Serial` | 521 (489 to 590) | 562 (553 to 660) | 876 (870 to 999) | 1,696 (1,262 to 1,755) |
| `x86-64-v4` | 503 bytes | `X86Avx512` | 2,191 (2,134 to 2,547) | 2,204 (2,156 to 2,324) | 2,184 (2,169 to 2,458) | 2,344 (2,248 to 2,693) |
| `x86-64-v4` | 503 bytes | `Serial` | 2,164 (2,104 to 2,518) | 2,504 (2,330 to 3,040) | 2,671 (2,661 to 2,953) | 5,351 (5,225 to 5,990) |
| `native` | 55 bytes | `X86Avx512` | 304 (302 to 397) | 309 (305 to 328) | 310 (308 to 357) | 357 (352 to 468) |
| `native` | 55 bytes | `Serial` | 285 (259 to 344) | 352 (302 to 366) | 352 (340 to 438) | 692 (654 to 911) |
| `native` | 119 bytes | `X86Avx512` | 570 (556 to 737) | 561 (559 to 570) | 621 (565 to 759) | 699 (601 to 925) |
| `native` | 119 bytes | `Serial` | 476 (469 to 688) | 547 (544 to 635) | 706 (623 to 804) | 1,358 (1,203 to 1,586) |
| `native` | 503 bytes | `X86Avx512` | 2,131 (2,091 to 2,382) | 2,135 (2,110 to 3,068) | 2,140 (2,114 to 2,662) | 2,332 (2,299 to 2,396) |
| `native` | 503 bytes | `Serial` | 2,009 (1,969 to 2,249) | 2,698 (2,329 to 4,252) | 2,699 (2,639 to 2,909) | 5,262 (5,244 to 6,067) |

With six or seven messages the faster path depends on the length and the
build. With eight the parallel path has the lower median in every row pair but
one, the 55-byte messages under `x86-64-v4`, where the two tie within the
spread. In a build whose target has AVX, `finish_reset` therefore asks for
eight times the blocks of the longest message.

The tables show the gain of each unsafe block on x86-64. Over the four
builds and all lengths in the first table:

- The call in `sha256_detected` makes SHA-256 3.3 to 7.8 times as fast as
  the portable path. The batches of the two never overlap.
- The call in `sha512_detected` makes SHA-512 1.2 to 2.2 times as fast at the
  median. The slowest batches of the one overlap the fastest of the other at
  some lengths in every build.
- The call in `batch_detected` makes a full batch 1.4 to 2.5 times as fast as
  sixteen messages one after the other on the SHA extensions, and 8 to 17
  times as fast as on the portable path. With eight messages the gain over
  the SHA extensions is between none and 1.5 times.

A WebAssembly build has the portable path alone and contains no unsafe code.
Run by Node.js 27, SHA-256 takes 254 ns for 32 bytes, 4,483 ns for 1 KiB and
4.26 ms for 1 MiB, and SHA-512 takes 322 ns, 3,171 ns and 2.71 ms. A caller
outside the repository timed them from JavaScript over 25 batches, startup
excluded.

### Against the source of the move

The kernels come from the SHA-2 module of PurRDF. One program timed both on
1 MiB in 101 alternating pairs of batches. This is the median over the pairs of
the time here divided by the time there, in two runs of the program for each
build.

| `target-cpu` | SHA-256, `X86Sha` | SHA-256, portable | SHA-512, `X86Avx512Vl` | SHA-512, portable |
| --- | --- | --- | --- | --- |
| `x86-64` | 1.000 and 1.001 | 0.869 and 0.870 | 1.008 and 1.004 | 0.909 and 0.907 |
| `native` | 0.999 and 1.001 | 0.893 and 0.884 | 0.919 and 0.936 | 0.895 and 0.883 |

The paths on processor instructions are as fast as their source within one
percent in the `x86-64` build. In the `native` build SHA-512 is faster by 6 to
8 percent. The portable paths are faster in both.

The rounds of the AVX-512 kernel for SHA-512 add their last sums in a fixed
grouping. With the same sums added from the left, the compiler packs the rounds
into vectors in the `native` build. On 1 MiB that form took 2.3 to 2.5 times
the time of the source kernel. In the `x86-64` build the two groupings are
equal within the spread.

### 64-bit Arm

The two unsafe calls that x86-64 and 64-bit Arm share also gain on Arm. These
are medians in nanoseconds for one call, with the least and the greatest of 25
batches in brackets.

| Operation | 32 bytes | 64 bytes | 256 bytes | 1 KiB | 8 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| SHA-256, `Aarch64Sha2` | 45.1 (44.8 to 45.4) | 81.4 (81.3 to 81.6) | 193.8 (193.5 to 194.1) | 642.4 (642.1 to 642.9) | 4,834.2 (4,832.7 to 4,946.0) | 615,904.4 (614,540.4 to 618,198.5) |
| SHA-256, portable | 214.0 (213.8 to 215.6) | 416.1 (415.4 to 417.3) | 1,016.4 (1,014.7 to 1,019.6) | 3,420.2 (3,417.7 to 3,424.9) | 25,788.4 (25,760.9 to 25,866.2) | 3,276,136.5 (3,271,508.5 to 3,280,980.5) |
| `Sha256::digest` | 45.3 (45.2 to 45.4) | 82.3 (82.2 to 82.5) | 194.7 (194.4 to 194.9) | 644.0 (643.5 to 656.4) | 4,836.4 (4,834.3 to 4,843.5) | 614,926.4 (614,038.4 to 617,441.4) |
| `Sha256`, one `update` | 54.5 (54.4 to 54.6) | 93.4 (93.3 to 93.6) | 207.3 (207.1 to 207.4) | 661.3 (661.0 to 662.5) | 4,853.3 (4,851.8 to 4,864.5) | 614,968.4 (614,278.4 to 617,101.4) |
| SHA-512, `Aarch64Sha512` | 116.3 (116.0 to 116.4) | 116.7 (116.6 to 117.3) | 319.8 (319.6 to 328.2) | 929.3 (928.8 to 931.0) | 6,614.8 (6,611.6 to 6,619.7) | 833,916.5 (833,166.6 to 835,351.6) |
| SHA-512, portable | 274.0 (273.7 to 274.6) | 274.1 (273.8 to 282.8) | 786.6 (785.9 to 788.3) | 2,328.4 (2,326.3 to 2,331.3) | 16,677.5 (16,663.2 to 16,710.8) | 2,105,705.5 (2,101,577.5 to 2,134,746.5) |
| `Sha512::digest` | 117.6 (117.4 to 117.8) | 117.5 (117.3 to 117.7) | 319.7 (319.5 to 320.1) | 929.0 (928.5 to 931.8) | 6,615.1 (6,611.5 to 6,621.0) | 833,164.5 (832,523.5 to 836,587.6) |
| `Sha512`, one `update` | 125.7 (125.5 to 128.5) | 128.8 (126.1 to 129.1) | 334.0 (333.7 to 335.7) | 945.2 (944.8 to 946.1) | 6,630.2 (6,626.1 to 6,641.2) | 833,645.6 (832,958.6 to 835,118.8) |

The call in `sha256_detected` makes SHA-256 4.7 to 5.3 times as fast as the
portable path, and the call in `sha512_detected` makes SHA-512 2.3 to 2.5
times as fast. The batches of the two paths overlap at no length.

A batch has no parallel path on this processor family. `finish_reset`
therefore always takes `Serial`, whatever the number of messages, and that is
the faster of the two paths in every column. These are the times to fill a
batch with 1 to 16 messages of one length and empty it.

| Message | Path | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 12 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 55 bytes | `Serial` | 85.3 (84.9 to 85.6) | 112.2 (111.4 to 112.9) | 150.3 (148.5 to 151.5) | 183.7 (182.3 to 184.5) | 218.2 (217.3 to 218.8) | 254.2 (252.2 to 260.4) | 292.5 (291.2 to 293.1) | 318.2 (316.4 to 319.4) | 452.5 (451.6 to 453.4) | 590.1 (588.3 to 591.8) |
| 55 bytes | `Portable` | 244.7 (244.5 to 245.0) | 459.6 (459.2 to 463.1) | 675.0 (674.2 to 675.7) | 896.7 (895.8 to 897.8) | 1,114.0 (1,112.6 to 1,115.7) | 1,333.8 (1,332.5 to 1,335.8) | 1,548.3 (1,546.9 to 1,552.4) | 1,763.4 (1,761.9 to 1,770.1) | 2,623.2 (2,620.2 to 2,631.6) | 3,482.6 (3,479.6 to 3,494.4) |
| 55 bytes | `finish_reset` | 94.3 (93.9 to 94.5) | 121.9 (121.5 to 122.4) | 162.8 (162.6 to 163.6) | 196.5 (195.7 to 197.1) | 232.4 (232.2 to 233.1) | 266.1 (265.4 to 267.0) | 305.0 (304.4 to 305.2) | 333.8 (333.1 to 334.7) | 465.5 (464.5 to 468.5) | 605.2 (604.4 to 605.9) |
| 119 bytes | `Serial` | 124.3 (123.7 to 124.9) | 188.5 (188.1 to 189.5) | 254.8 (254.5 to 255.5) | 321.6 (320.9 to 321.9) | 391.6 (390.8 to 395.2) | 457.1 (456.5 to 457.7) | 521.7 (520.4 to 523.1) | 588.7 (588.1 to 589.5) | 845.0 (843.8 to 850.5) | 1,109.4 (1,106.0 to 1,111.5) |
| 119 bytes | `Portable` | 446.1 (445.7 to 447.7) | 864.4 (863.7 to 867.1) | 1,283.0 (1,281.9 to 1,284.8) | 1,708.1 (1,706.6 to 1,709.5) | 2,130.9 (2,127.4 to 2,137.1) | 2,548.8 (2,546.5 to 2,553.4) | 2,965.5 (2,962.9 to 2,968.4) | 3,381.3 (3,379.1 to 3,384.6) | 5,047.8 (5,044.8 to 5,055.8) | 6,715.4 (6,710.7 to 6,724.9) |
| 119 bytes | `finish_reset` | 132.9 (132.7 to 133.4) | 198.3 (198.1 to 198.5) | 265.2 (264.9 to 265.7) | 331.5 (331.0 to 333.1) | 401.6 (400.5 to 405.1) | 467.4 (466.6 to 468.6) | 533.2 (532.5 to 536.6) | 599.2 (598.2 to 599.7) | 856.5 (855.6 to 857.8) | 1,123.1 (1,122.5 to 1,123.9) |
| 503 bytes | `Serial` | 355.3 (354.8 to 356.4) | 653.8 (653.3 to 655.0) | 952.1 (951.4 to 954.5) | 1,247.9 (1,246.8 to 1,259.7) | 1,550.2 (1,549.0 to 1,555.8) | 1,845.6 (1,844.7 to 1,847.6) | 2,142.9 (2,141.2 to 2,145.6) | 2,439.6 (2,438.0 to 2,444.0) | 3,620.7 (3,619.0 to 3,624.3) | 4,808.6 (4,806.3 to 4,817.3) |
| 503 bytes | `Portable` | 1,666.8 (1,665.3 to 1,667.9) | 3,304.2 (3,301.6 to 3,308.5) | 4,937.2 (4,932.4 to 4,945.9) | 6,569.1 (6,563.7 to 6,577.9) | 8,203.5 (8,192.2 to 8,216.2) | 9,830.9 (9,825.9 to 9,842.7) | 11,457.8 (11,447.6 to 11,514.9) | 13,089.1 (13,078.9 to 13,103.0) | 19,613.4 (19,600.0 to 19,698.0) | 26,137.6 (26,125.4 to 26,161.9) |
| 503 bytes | `finish_reset` | 364.4 (364.2 to 365.1) | 662.0 (661.5 to 662.5) | 959.7 (959.2 to 961.7) | 1,256.0 (1,255.4 to 1,257.2) | 1,558.9 (1,558.2 to 1,560.7) | 1,854.7 (1,853.4 to 1,855.9) | 2,151.8 (2,150.9 to 2,155.1) | 2,449.0 (2,448.1 to 2,459.7) | 3,629.7 (3,628.4 to 3,631.8) | 4,819.5 (4,817.2 to 4,822.8) |

These figures come from a hosted GitHub Actions machine, the runner
`ubuntu-24.04-arm` with the image `ubuntu24-arm64/20261213.212`, on one thread
with rustc 1.103.0-nightly (33686a574) and the default build target. The log
does not name the processor. The CI job `NEON kernels` compares the paths and
times them again.

### The SHA512 extension of x86-64

The extension has no kernel here, because no processor with it was available to
run and measure one. A processor that has it takes the AVX-512 path if it can
and the portable path otherwise.

### Machine and command

The machine for x86-64 and WebAssembly is an AMD Ryzen AI Max+ 395 with 93 GiB
of memory, Linux 7.3 and rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the
machine busy during the runs, which widens the spread. Compare the rows of
one build with each other, not one build with the next. Repeat the
measurement with the command below.

```sh
make bench CRATE=thin-rust-sha2
```

The benchmark warms up, doubles the calls in a batch until it takes 4 ms and
then times 25 batches. It prints each path that the machine can run.

### Borrowed SHA-256 groups

Medians in nanoseconds for one group, with the minimum and maximum.
The direct and borrowed forms use the same output slots. The multipart
form reuses its batch and includes pushing and finishing every group.

| Message lengths in bytes | Direct | Borrowed | Reused multipart |
| --- | ---: | ---: | ---: |
| 1, 55, 56, 503 | 629 (627 to 836) | 650 (642 to 658) | 695 (686 to 699) |
| 16 of 55 | 1,113 (1,097 to 1,154) | 557 (551 to 617) | 470 (411 to 474) |
| 16 of 503 | 5,962 (5,952 to 6,462) | 2,609 (2,562 to 2,646) | 2,347 (2,329 to 2,385) |
| 16 of 504 | 6,748 (6,693 to 6,766) | 6,686 (6,672 to 7,359) | Above the limit |

The caller checks each result against a direct call. Messages contain
byte 75. Seven batches of 2,000 groups follow two warm-ups. One thread
runs on a busy Ryzen AI Max+ 395 with 93 GiB, x86-64 Linux, AVX-512
available, Rust `1.103.0-nightly` (`47a8f579a`), optimization level 3,
default target features and the workspace dependencies.

The borrowed call checks output capacity once. Serial groups read the
original slices. Only the first parallel group enters the function that
reserves the lanes. Later parallel groups reuse them. In the assembly of
this build the entry subtracts 296 bytes from the stack pointer and the
separate function subtracts 8,520. These instructions exclude saved
registers and callees. They give no upper bound for other builds.

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for
  each of them.
- A hasher holds its state and one partial block. A `Sha256Batch` holds a
  little more than 8 KiB inline, so keep one and reuse it.
- Build without the `std` feature for a target that has the features of one
  path. The run-time detection is then left out.

## Trade-offs

- `digest` and `digest_with_backend` give the same bytes. Name a path only to
  compare or time it: a named path does not follow the processor.
- The order of the paths is fixed and comes from these measurements on x86-64
  and 64-bit Arm. Another processor with the same features can rank them
  differently.
- A batch copies each message into its lane. Without a parallel path that
  copy gains nothing over `Sha256::digest`.
- A batch is as slow as its longest message, so keep messages of like length
  together.
- Dropping a hasher or a batch overwrites its message bytes.
- The hardware paths add three unsafe calls, each behind a check of the
  features. All three are in `src/kernel.rs`.
