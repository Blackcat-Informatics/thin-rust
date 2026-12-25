<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-sha2`

The cost of a digest is one compression for each block of the padded
message: 64 bytes for SHA-224 and SHA-256, 128 bytes for SHA-384 and
SHA-512. See the [README](README.md) for the items.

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
- Fill a `Sha256Batch` with short messages of like length on a processor
  with AVX-512. `Sha256Batch::is_parallel` answers whether that gains.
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

### 64-bit Arm

No figure for 64-bit Arm is recorded, and none is claimed. The crate selects
the SHA2 and SHA512 instructions where the processor has them. The CI job
`NEON kernels` compares those paths with the portable one and times them on
every change. This table is the place for its medians.

| Path | 64 bytes | 1 KiB | 1 MiB |
| --- | --- | --- | --- |
| SHA-256, `Aarch64Sha2` | not recorded | not recorded | not recorded |
| SHA-256, portable | not recorded | not recorded | not recorded |
| SHA-512, `Aarch64Sha512` | not recorded | not recorded | not recorded |
| SHA-512, portable | not recorded | not recorded | not recorded |

### The SHA512 extension of x86-64

The extension has no kernel here, because no processor with it was available to
run and measure one. A processor that has it takes the AVX-512 path if it can
and the portable path otherwise.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the
machine busy during the runs, which widens the spread. Compare the rows of
one build with each other, not one build with the next. Repeat the
measurement with the command below.

```sh
make bench CRATE=thin-rust-sha2
```

The benchmark warms up, doubles the calls in a batch until it takes 4 ms and
then times 25 batches. It prints each path that the machine can run.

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
- The order of the paths is fixed. On x86-64 it follows these measurements, and
  another processor with the same features can rank them differently. On 64-bit
  Arm no recorded measurement supports it.
- A batch copies each message into its lane. Without a parallel path that
  copy gains nothing over `Sha256::digest`.
- A batch is as slow as its longest message, so keep messages of like length
  together.
- Dropping a hasher or a batch overwrites its message bytes.
- The hardware paths add three unsafe calls, each behind a check of the
  features. All three are in `src/kernel.rs`.
