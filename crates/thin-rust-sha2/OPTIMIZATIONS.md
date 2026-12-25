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
  the machine below SHA-256 takes less than half the time of SHA-512 with
  processor instructions, and SHA-512 is the faster one on the portable path
  from 64 bytes on.

## Maximum throughput

These are medians in nanoseconds for one call, with the least and the
greatest of 25 batches in brackets. The build is release for the default
`x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Operation | 32 bytes | 64 bytes | 256 bytes | 1 KiB | 8 KiB | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| SHA-256, `X86Sha` | 48 (45 to 63) | 78 (75 to 86) | 187 (170 to 255) | 564 (536 to 770) | 3,863 (3,683 to 5,508) | 584,394 (502,460 to 894,908) |
| SHA-256, portable | 226 (176 to 271) | 405 (356 to 599) | 1,030 (790 to 1,386) | 3,365 (2,709 to 4,510) | 24,713 (20,388 to 47,410) | 2,722,285 (2,465,498 to 3,964,454) |
| `Sha256::digest` | 50 (43 to 58) | 81 (66 to 100) | 206 (172 to 331) | 551 (530 to 861) | 4,927 (4,660 to 6,280) | 515,715 (486,683 to 750,156) |
| `Sha256`, one `update` | 58 (46 to 72) | 91 (85 to 197) | 219 (163 to 2,562) | 558 (527 to 678) | 4,772 (4,443 to 6,858) | 551,524 (475,407 to 791,786) |
| SHA-512, `X86Avx512Vl` | 155 (123 to 200) | 166 (139 to 258) | 478 (383 to 544) | 1,250 (1,142 to 1,642) | 9,200 (8,192 to 12,170) | 1,268,623 (982,115 to 1,835,182) |
| SHA-512, portable | 261 (202 to 371) | 304 (211 to 570) | 615 (586 to 948) | 2,130 (1,762 to 2,749) | 16,127 (13,048 to 29,209) | 2,323,893 (1,754,950 to 4,786,462) |
| `Sha512::digest` | 167 (137 to 205) | 183 (149 to 276) | 464 (438 to 9,307) | 1,165 (1,130 to 1,560) | 10,021 (8,490 to 12,825) | 1,287,612 (1,088,142 to 2,616,039) |
| `Sha512`, one `update` | 168 (153 to 205) | 193 (157 to 272) | 550 (414 to 723) | 1,276 (1,173 to 1,668) | 11,226 (8,429 to 17,036) | 1,169,524 (994,007 to 1,895,452) |

The next table has the median in nanoseconds to fill a batch with 1 to 16
messages of one length and empty it, in the same build. With their padding
the messages take one, two and eight blocks.

| Message | Path | 1 | 2 | 4 | 6 | 8 | 12 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 55 bytes | `X86Avx512` | 357 | 217 | 214 | 231 | 388 | 368 | 466 |
| 55 bytes | `Serial` | 70 | 123 | 204 | 281 | 560 | 833 | 1,151 |
| 55 bytes | `Portable` | 214 | 500 | 770 | 1,597 | 2,094 | 4,269 | 6,036 |
| 55 bytes | `finish_reset` | 85 | 136 | 224 | 478 | 398 | 429 | 644 |
| 119 bytes | `X86Avx512` | 860 | 571 | 598 | 624 | 634 | 686 | 704 |
| 119 bytes | `Serial` | 150 | 263 | 506 | 719 | 978 | 1,404 | 1,914 |
| 119 bytes | `Portable` | 568 | 1,089 | 2,236 | 3,652 | 5,474 | 8,750 | 10,022 |
| 119 bytes | `finish_reset` | 178 | 278 | 516 | 739 | 958 | 698 | 782 |
| 503 bytes | `X86Avx512` | 2,202 | 2,641 | 3,231 | 2,494 | 2,252 | 2,403 | 2,360 |
| 503 bytes | `Serial` | 430 | 791 | 1,730 | 2,580 | 3,066 | 4,611 | 6,331 |
| 503 bytes | `Portable` | 2,491 | 5,426 | 9,591 | 13,804 | 17,893 | 24,690 | 71,982 |
| 503 bytes | `finish_reset` | 476 | 958 | 1,672 | 2,386 | 2,277 | 2,520 | 2,379 |

A parallel path costs the same for one message as for sixteen, so the
number of messages decides. `finish_reset` takes it when the blocks of all
messages number at least eight times those of the longest. Where SHA-256
has no processor instructions, twice is enough.

A build for a newer processor changes the code of each path. These are the
medians in nanoseconds for one message and for a batch in such builds on the
same machine. `native` is the build for its own processor.

| `target-cpu` | Input | SHA-256 portable | `X86Sha` | SHA-512 portable | `X86Avx512Vl` |
| --- | --- | --- | --- | --- | --- |
| `x86-64-v3` | 64 bytes | 353 | 59 | 271 | 163 |
| `x86-64-v3` | 1 KiB | 2,809 | 508 | 2,106 | 1,598 |
| `x86-64-v3` | 1 MiB | 2,910,144 | 592,581 | 1,798,377 | 1,093,260 |
| `x86-64-v4` | 64 bytes | 603 | 89 | 427 | 258 |
| `x86-64-v4` | 1 KiB | 5,464 | 828 | 3,205 | 2,220 |
| `x86-64-v4` | 1 MiB | 4,977,544 | 809,865 | 2,620,058 | 1,784,275 |
| `native` | 64 bytes | 453 | 78 | 319 | 212 |
| `native` | 1 KiB | 5,146 | 752 | 2,688 | 1,853 |
| `native` | 1 MiB | 3,964,404 | 828,182 | 2,629,882 | 1,723,660 |

| `target-cpu` | Path | 4 of 55 bytes | 8 of 55 bytes | 16 of 55 bytes | 4 of 503 bytes | 8 of 503 bytes | 16 of 503 bytes |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `x86-64-v3` | `X86Avx512` | 304 | 374 | 477 | 2,149 | 2,164 | 2,332 |
| `x86-64-v3` | `Serial` | 209 | 369 | 730 | 1,379 | 2,714 | 5,474 |
| `x86-64-v4` | `X86Avx512` | 342 | 333 | 435 | 2,158 | 2,232 | 2,336 |
| `x86-64-v4` | `Serial` | 224 | 365 | 789 | 1,358 | 2,835 | 5,580 |
| `native` | `X86Avx512` | 336 | 354 | 440 | 2,252 | 2,229 | 2,667 |
| `native` | `Serial` | 191 | 395 | 700 | 1,470 | 2,878 | 5,528 |

The tables show the gain of each unsafe block on this machine. Over the four
builds and all lengths in the first table:

- The call in `sha256_detected` makes SHA-256 4.4 to 7.3 times as fast as
  the portable path. The batches of the two never overlap.
- The call in `sha512_detected` makes SHA-512 1.3 to 1.8 times as fast at the
  median. The slowest batches of the one overlap the fastest of the other at
  some lengths in every build.
- The call in `batch_detected` makes a full batch 1.5 to 2.7 times as fast as
  sixteen messages one after the other on the SHA extensions, and more than
  ten times as fast as on the portable path. With eight messages the gain
  over the SHA extensions is between none and 1.5 times.

A WebAssembly build has the portable path alone and contains no unsafe code.
Run by Node.js 27, SHA-256 takes 254 ns for 32 bytes, 4,483 ns for 1 KiB and
4.26 ms for 1 MiB, and SHA-512 takes 322 ns, 3,171 ns and 2.71 ms. A caller
outside the repository timed them from JavaScript over 25 batches, startup
excluded.

Two things are not measured:

- The paths for 64-bit Arm. They are selected where the processor has their
  instructions. The CI job `NEON kernels` compares them with the portable
  path and times them on every change.
- The path `X86Sha512`. No processor with the SHA512 extension of x86-64 has
  run it, so it is never selected.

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
- The order of the paths is fixed and comes from these measurements. Another
  processor with the same features can rank them differently.
- A batch copies each message into its lane. Without a parallel path that
  copy gains nothing over `Sha256::digest`.
- A batch is as slow as its longest message, so keep messages of like length
  together.
- Dropping a hasher or a batch overwrites its message bytes.
- The hardware paths add three unsafe calls, each behind a check of the
  features. All three are in `src/kernel.rs`.
