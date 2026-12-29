<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-aes`

The mode and the processor instructions decide the speed. CBC encryption
depends on each preceding block. CBC decryption and the authenticated
modes can use several independent blocks at once. See the [README](README.md) for the
modes.

## Resources

Use caller storage for GCM and GCM-SIV with a trailing or detached tag.
Keep GCM nonces unique per key. CBC takes whole blocks, an explicit IV
and authentication by the protocol. No operation allocates.

## Automatic

- `new` takes the fastest backend of the processor, once for the key. No later call
  asks again.
- With `std` the standard library detects the instructions at run time.
- CBC uses the encryption schedule in both directions. Decryption works on
  independent groups and reads each preceding ciphertext before replacing it.
  Encryption has one chain per call.
- In authenticated modes, text goes through the cipher and the hash in one pass over the buffer, except where
  GCM-SIV seals: its tag must be known before the first byte is encrypted.
- For independent blocks the kernels start 8, 12 or 16 blocks side by side. The hash sums the products of a
  pass and reduces the sum once.
- In authenticated modes a text shorter than a pass costs the kernels one, two, four or eight blocks, and the
  block for the tag goes through the cipher beside them.
- In counter mode the portable form encrypts 16 blocks in one pass of bit planes, and the rest of a
  text in passes of 4.
- For GCM the key expansion of the kernels encrypts the block that gives the hash key along with
  it.
- GCM-SIV computes only as many powers of its hash key as the message needs.

## Opt-in

- Use `encrypt_in_place` and `decrypt_in_place` for a trailing tag in either
  authenticated mode. Reserve the last 16 bytes for it. Detached calls suit
  separate buffers. Both paths share the cipher and avoid moving the message.
- Use `Aes256Gcm::encrypt_once_detached` or `decrypt_once_detached` for a key
  that serves only one message. The kernel prepares powers in groups sized
  for the message and associated data. The portable path needs no table.
- Keep one `Aes256Gcm` or `Aes256GcmSiv` for all messages under a key. A new
  GCM key costs two to three times as much as sealing 16 bytes.
- Without `std`, state the instructions in the build target, as with
  `-C target-cpu=native`. Otherwise that build takes the portable form, also on a
  processor that has them.
- Leave `codegen-units` at the default of the release profile for the portable form.
  With one unit it takes 31 to 32 percent more cycles for 16,384 bytes.
- Build for WebAssembly with `-C target-feature=+simd128`. The compiler then uses
  vectors in the portable form: a long message retires 25 percent fewer instructions.
- Take GCM in place of GCM-SIV for short messages where a nonce cannot repeat. At 16
  bytes it takes 33 to 42 percent of the cycles with the instructions.

## Maximum throughput

### CBC and single-message GCM

Run `make bench CRATE=thin-rust-aes`. The following medians and median
absolute deviations cover 25 samples per operation after warmup on one
thread of a Ryzen AI Max+ 395 with 93 GiB of RAM, Linux 7.3.8, Rust
1.103.0-nightly (`47a8f579a`) and Cargo 1.103.0-nightly. The build uses
the managed release profile on x86-64. The input repeats bytes 0 through
255 for CBC with a reusable key. Each call transforms the previous output,
with no copy in the timed region. The benchmark checks each backend against
the portable implementation before timing it.

| CBC operation | Portable | AES-NI | VAES, 512-bit backend |
| --- | ---: | ---: | ---: |
| Encrypt 16 bytes | 641 ± 24 ns | 22.9 ± 0.2 ns | 22.9 ± 0.6 ns |
| Decrypt 16 bytes | 740 ± 13 ns | 23.4 ± 0.2 ns | 25.1 ± 1.3 ns |
| Encrypt 32 bytes | 1,290 ± 83 ns | 22.9 ± 0.1 ns | 22.6 ± 0.2 ns |
| Decrypt 32 bytes | 648 ± 58 ns | 23.4 ± 0.3 ns | 23.2 ± 0.4 ns |
| Encrypt 64 bytes | 2,455 ± 48 ns | 40.1 ± 0.6 ns | 28.7 ± 0.7 ns |
| Decrypt 64 bytes | 686 ± 55 ns | 23.3 ± 0.3 ns | 23.1 ± 0.3 ns |
| Encrypt 16,384 bytes | 666 ± 26 µs | 20.16 ± 0.11 µs | 20.20 ± 0.18 µs |
| Decrypt 16,384 bytes | 139.5 ± 3.2 µs | 2.61 ± 0.03 µs | 0.673 ± 0.005 µs |

At 16,384 bytes the 512-bit backend reaches 22.68 GiB/s for decryption and
773.5 MiB/s for encryption. It uses single-block instructions for encryption
and for decryption below 16 blocks. The 256-bit backend decrypts 12 blocks
per pass and took 1.562 ± 0.038 µs at 16,384 bytes in a separate build.
To exercise it without the polynomial multiply instructions, run

```sh
RUSTFLAGS=-Ctarget-feature=+aes,+ssse3,+avx2,+vaes cargo bench --locked \
  -p thin-rust-aes --no-default-features --bench thin-rust-aes-baseline -- cbc
```

With a fresh key per message, expansion and drop count toward the time.
The GCM comparison below uses the default backend and empty associated
data. The machine ran other workloads. Compare large differences within a
run. Small differences between builds can come from host load.

| Bytes | New GCM cipher and seal | Single-message GCM seal |
| ---: | ---: | ---: |
| 16 | 87.9 ± 2.2 ns | 52.1 ± 0.2 ns |
| 32 | 103.8 ± 5.6 ns | 73.8 ± 4.1 ns |
| 64 | 116.1 ± 2.0 ns | 101.1 ± 0.9 ns |
| 256 | 133.3 ± 5.8 ns | 133.0 ± 20.0 ns |
| 16,384 | 1.900 ± 0.025 µs | 2.022 ± 0.072 µs |

The shorter setup helps small messages. At a full pass the same powers
are needed. Reuse a key when the protocol permits it. GCM-SIV already
limits the powers for each derived key. With a reusable key its 16,384-byte
seal took 1.740 ± 0.018 µs on the 512-bit backend. It needs a second pass
because the tag determines the starting counter.

### Authenticated modes in cycles

A figure is the number of user-mode cycles for one call: the median of nine differences
between a run and a run with half as many calls. The brackets hold the second lowest and
the second highest of the nine. The associated data are empty. An opening succeeds, and
its figure holds the copy of the ciphertext into the buffer before it. The build has
`opt-level = 3`, 16 codegen units and no link-time optimization across crates, as the
release profile has by default.

| Work | Portable | `X86Aesni` | `X86Vaes`, 256 bits | `X86Vaes`, 512 bits |
| --- | ---: | ---: | ---: | ---: |
| GCM, seal, 16 bytes | 2,438 (2,344 to 2,466) | 111 (106 to 114) | 108 (101 to 120) | 99 (95 to 105) |
| GCM, open, 16 bytes | 2,344 (2,255 to 2,505) | 117 (113 to 122) | 98 (76 to 117) | 95 (85 to 119) |
| GCM-SIV, seal, 16 bytes | 11,158 (10,951 to 11,574) | 266 (247 to 275) | 281 (249 to 317) | 271 (262 to 288) |
| GCM-SIV, open, 16 bytes | 10,790 (9,983 to 11,687) | 289 (274 to 311) | 294 (290 to 313) | 264 (245 to 272) |
| GCM, seal, 64 bytes | 4,851 (4,557 to 5,299) | 178 (158 to 201) | 168 (127 to 187) | 150 (140 to 158) |
| GCM, open, 64 bytes | 4,612 (4,345 to 4,748) | 183 (171 to 190) | 178 (148 to 190) | 141 (135 to 160) |
| GCM-SIV, seal, 64 bytes | 11,912 (11,514 to 12,127) | 446 (394 to 474) | 435 (415 to 447) | 404 (391 to 437) |
| GCM-SIV, open, 64 bytes | 12,435 (11,957 to 13,185) | 429 (416 to 452) | 396 (380 to 414) | 369 (343 to 396) |
| GCM, seal, 256 bytes | 9,812 (9,350 to 10,156) | 348 (280 to 445) | 295 (255 to 320) | 147 (124 to 156) |
| GCM, open, 256 bytes | 9,800 (9,520 to 10,042) | 382 (338 to 506) | 274 (248 to 323) | 147 (134 to 169) |
| GCM-SIV, seal, 256 bytes | 17,405 (16,867 to 17,504) | 685 (655 to 692) | 572 (556 to 590) | 440 (420 to 488) |
| GCM-SIV, open, 256 bytes | 17,546 (16,352 to 18,221) | 641 (560 to 710) | 554 (537 to 575) | 458 (427 to 501) |
| GCM, seal, 1,400 bytes | 44,564 (42,737 to 48,233) | 1,544 (1,477 to 1,784) | 930 (895 to 1,006) | 642 (634 to 664) |
| GCM, open, 1,400 bytes | 44,990 (44,103 to 46,231) | 1,801 (1,445 to 1,985) | 1,136 (1,036 to 1,173) | 668 (634 to 684) |
| GCM-SIV, seal, 1,400 bytes | 51,282 (48,232 to 52,267) | 1,978 (1,850 to 2,120) | 1,182 (1,165 to 1,246) | 931 (815 to 1,039) |
| GCM-SIV, open, 1,400 bytes | 51,108 (48,979 to 53,985) | 1,830 (1,540 to 1,871) | 1,272 (1,228 to 1,296) | 962 (926 to 978) |
| GCM, seal, 16,384 bytes | 496,720 (447,106 to 536,740) | 15,514 (13,147 to 17,516) | 9,003 (8,483 to 9,337) | 5,687 (5,650 to 5,897) |
| GCM, open, 16,384 bytes | 471,492 (443,887 to 499,640) | 18,599 (16,437 to 23,101) | 10,744 (9,597 to 11,056) | 5,378 (4,731 to 5,747) |
| GCM-SIV, seal, 16,384 bytes | 457,264 (414,881 to 488,828) | 19,035 (17,157 to 21,114) | 9,544 (9,223 to 9,779) | 5,280 (4,884 to 5,573) |
| GCM-SIV, open, 16,384 bytes | 471,457 (451,800 to 493,533) | 18,596 (16,518 to 21,834) | 9,070 (8,820 to 9,925) | 6,202 (5,917 to 6,226) |
| GCM, new key | 5,211 (4,969 to 5,526) | 250 (227 to 265) | 266 (253 to 268) | 278 (263 to 304) |
| GCM-SIV, new key | 3,274 (2,679 to 3,440) | 73 (56 to 77) | 79 (72 to 98) | 75 (67 to 82) |
| GCM, new key and seal, 32 bytes | 7,664 (7,453 to 7,934) | 372 (351 to 380) | 372 (348 to 382) | 357 (312 to 363) |
| GCM-SIV, new key and seal, 32 bytes | 14,866 (13,575 to 15,476) | 415 (380 to 489) | 413 (367 to 439) | 410 (393 to 425) |
| GCM, new key and seal, 256 bytes | 15,136 (14,822 to 15,421) | 588 (556 to 621) | 537 (513 to 572) | 408 (400 to 414) |
| GCM-SIV, new key and seal, 256 bytes | 20,417 (19,305 to 21,285) | 742 (710 to 768) | 665 (628 to 757) | 523 (508 to 536) |

At 16,384 bytes, against the backend one column to the left:

- `X86Aesni` takes 1/24 to 1/32 of the cycles of the portable form.
- `X86Vaes` with 256 bits takes 49 to 58 percent of the cycles of `X86Aesni`.
- `X86Vaes` with 512 bits takes 50 to 68 percent of the cycles with 256 bits.

At 16 bytes the wider vectors gain little: `X86Vaes` with 512 bits takes 81 to 102
percent of the cycles of `X86Aesni`.

### Codegen units

The portable form depends on how the compiler divides the crate. With one codegen unit
it leaves more of the bit planes on the stack:

| Work | 16 units | One unit |
| --- | ---: | ---: |
| GCM, seal, 16,384 bytes, cycles | 465,997 | 611,069 |
| GCM, seal, 16,384 bytes, instructions | 1,645,713 | 2,171,632 |
| GCM-SIV, seal, 16,384 bytes, cycles | 461,029 | 610,835 |
| GCM-SIV, seal, 16,384 bytes, instructions | 1,672,404 | 2,201,388 |

A message of 16 bytes costs the same in both.

### WebAssembly

The WebAssembly build has the portable form alone.

| Work | WebAssembly | WebAssembly with `simd128` |
| --- | ---: | ---: |
| GCM, seal, 16 bytes | 2,815 (2,376 to 3,510) | 2,868 (2,354 to 3,780) |
| GCM, open, 16 bytes | 2,746 (2,228 to 4,042) | 3,170 (2,709 to 4,176) |
| GCM-SIV, seal, 16 bytes | 14,191 (12,992 to 14,392) | 14,285 (12,442 to 15,001) |
| GCM-SIV, open, 16 bytes | 12,880 (12,337 to 14,580) | 13,995 (13,248 to 14,507) |
| GCM, seal, 64 bytes | 5,635 (4,817 to 6,980) | 6,033 (5,649 to 8,010) |
| GCM, open, 64 bytes | 6,412 (5,400 to 7,984) | 5,694 (4,932 to 6,622) |
| GCM-SIV, seal, 64 bytes | 14,584 (13,753 to 15,346) | 13,708 (12,793 to 14,656) |
| GCM-SIV, open, 64 bytes | 13,288 (12,216 to 14,586) | 14,616 (13,667 to 16,094) |
| GCM, seal, 256 bytes | 14,746 (13,406 to 16,603) | 13,375 (9,074 to 15,106) |
| GCM, open, 256 bytes | 13,293 (11,170 to 17,190) | 11,040 (8,895 to 12,278) |
| GCM-SIV, seal, 256 bytes | 23,330 (21,427 to 24,366) | 19,994 (17,443 to 21,504) |
| GCM-SIV, open, 256 bytes | 21,932 (19,488 to 23,320) | 21,378 (18,305 to 23,320) |
| GCM, seal, 1,400 bytes | 67,630 (58,145 to 77,488) | 63,003 (54,299 to 70,383) |
| GCM, open, 1,400 bytes | 70,984 (65,087 to 77,950) | 58,505 (50,537 to 69,630) |
| GCM-SIV, seal, 1,400 bytes | 73,860 (65,182 to 79,480) | 69,206 (62,112 to 73,482) |
| GCM-SIV, open, 1,400 bytes | 76,840 (66,129 to 80,690) | 67,465 (56,971 to 74,366) |
| GCM, seal, 16,384 bytes | 730,506 (658,635 to 888,888) | 579,484 (522,898 to 637,451) |
| GCM, open, 16,384 bytes | 788,403 (684,762 to 864,233) | 579,215 (552,365 to 687,217) |
| GCM-SIV, seal, 16,384 bytes | 719,764 (600,427 to 839,587) | 617,293 (573,459 to 639,138) |
| GCM-SIV, open, 16,384 bytes | 738,225 (685,385 to 920,568) | 635,135 (597,829 to 660,375) |
| GCM, new key | 5,571 (4,381 to 7,051) | 5,866 (5,220 to 6,433) |
| GCM-SIV, new key | 3,410 (2,944 to 5,291) | 4,056 (3,486 to 4,993) |
| GCM, new key and seal, 32 bytes | 11,103 (7,785 to 11,883) | 9,142 (7,671 to 9,620) |
| GCM-SIV, new key and seal, 32 bytes | 16,536 (14,290 to 19,062) | 18,100 (16,180 to 19,266) |
| GCM, new key and seal, 256 bytes | 23,004 (19,984 to 25,012) | 17,705 (15,726 to 20,196) |
| GCM-SIV, new key and seal, 256 bytes | 26,022 (23,209 to 28,864) | 24,544 (22,117 to 27,942) |

At 16,384 bytes a message takes 1.5 to 1.7 times the cycles of the portable form in a
native build. The machine code comes from the runtime, so another one gives other
figures.

### Retired instructions

The load of the machine moves the cycles and leaves these as they are.

| Work | Portable | `X86Aesni` | `X86Vaes`, 256 bits | `X86Vaes`, 512 bits | WebAssembly | WebAssembly with `simd128` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GCM, seal, 16 bytes | 8,675 | 288 | 293 | 249 | 10,451 | 10,554 |
| GCM, open, 16 bytes | 8,717 | 329 | 331 | 289 | 10,530 | 10,662 |
| GCM-SIV, seal, 16 bytes | 41,825 | 607 | 600 | 544 | 48,941 | 49,905 |
| GCM-SIV, open, 16 bytes | 41,859 | 654 | 600 | 562 | 49,028 | 50,006 |
| GCM, seal, 64 bytes | 17,845 | 442 | 453 | 371 | 21,601 | 21,986 |
| GCM, open, 64 bytes | 17,889 | 476 | 492 | 412 | 21,710 | 22,040 |
| GCM-SIV, seal, 64 bytes | 43,732 | 849 | 836 | 737 | 51,698 | 52,587 |
| GCM-SIV, open, 64 bytes | 43,759 | 876 | 844 | 755 | 51,750 | 52,667 |
| GCM, seal, 256 bytes | 33,607 | 877 | 756 | 369 | 53,064 | 42,356 |
| GCM, open, 256 bytes | 33,657 | 997 | 852 | 420 | 53,175 | 42,474 |
| GCM-SIV, seal, 256 bytes | 59,539 | 1,280 | 1,152 | 796 | 82,562 | 72,319 |
| GCM-SIV, open, 256 bytes | 59,472 | 1,297 | 1,153 | 795 | 82,408 | 72,233 |
| GCM, seal, 1,400 bytes | 155,673 | 3,834 | 2,064 | 1,206 | 251,996 | 197,758 |
| GCM, open, 1,400 bytes | 155,810 | 4,320 | 2,485 | 1,358 | 252,363 | 198,100 |
| GCM-SIV, seal, 1,400 bytes | 181,592 | 4,115 | 2,348 | 1,613 | 277,192 | 223,774 |
| GCM-SIV, open, 1,400 bytes | 181,256 | 4,126 | 2,436 | 1,627 | 276,715 | 223,349 |
| GCM, seal, 16,384 bytes | 1,645,716 | 39,937 | 18,312 | 8,748 | 2,799,467 | 2,101,553 |
| GCM, open, 16,384 bytes | 1,646,536 | 45,365 | 22,624 | 9,823 | 2,800,272 | 2,104,891 |
| GCM-SIV, seal, 16,384 bytes | 1,672,403 | 38,324 | 17,028 | 8,797 | 2,774,550 | 2,076,149 |
| GCM-SIV, open, 16,384 bytes | 1,667,248 | 38,483 | 18,053 | 9,190 | 2,765,697 | 2,068,150 |
| GCM, new key | 19,579 | 411 | 370 | 339 | 23,019 | 23,732 |
| GCM-SIV, new key | 12,261 | 196 | 164 | 158 | 14,622 | 14,855 |
| GCM, new key and seal, 32 bytes | 28,889 | 768 | 724 | 627 | 34,388 | 35,248 |
| GCM-SIV, new key and seal, 32 bytes | 54,720 | 886 | 839 | 761 | 64,408 | 65,540 |
| GCM, new key and seal, 256 bytes | 53,185 | 1,287 | 1,125 | 707 | 76,179 | 66,088 |
| GCM-SIV, new key and seal, 256 bytes | 71,800 | 1,476 | 1,316 | 954 | 97,114 | 87,083 |

### 64-bit Arm

The CI job `NEON kernels` compares `Aarch64Aes` with the portable form on every change
and times both with `make bench CRATE=thin-rust-aes`. On the hosted `ubuntu-24.04-arm`
machine, in a build for the default target, the times are:

| Operation | Portable | `Aarch64Aes` | Portable over kernel |
| --- | ---: | ---: | ---: |
| GCM, seal, 16 bytes | 432.5 ns | 21.22 ns | 20.4 |
| GCM, open, 16 bytes | 436.8 ns | 21.48 ns | 20.3 |
| GCM, seal, 16,384 bytes | 112.1 µs | 4.722 µs | 23.7 |
| GCM, open, 16,384 bytes | 112.4 µs | 4.912 µs | 22.9 |
| GCM-SIV, seal, 16 bytes | 2.217 µs | 94.56 ns | 23.4 |
| GCM-SIV, open, 16 bytes | 2.219 µs | 92.04 ns | 24.1 |
| GCM-SIV, seal, 16,384 bytes | 112.6 µs | 4.258 µs | 26.4 |
| GCM-SIV, open, 16,384 bytes | 112.6 µs | 4.674 µs | 24.1 |
| GCM, new key | 1,097 ns | 82.23 ns | 13.3 |
| GCM-SIV, new key | 728.8 ns | 60.73 ns | 12.0 |

On the same class of hosted Arm runner with Rust 1.103.0-nightly
(`69d1f356e`), the CBC measurements below use a reusable key and 25 samples.
Each entry gives the median and median absolute deviation. The benchmark
uses synthetic data and times no IV generation.

| CBC operation | Portable | `Aarch64Aes` |
| --- | ---: | ---: |
| Encrypt 16 bytes | 360.1 ± 0.1 ns | 10.90 ± 0.002 ns |
| Decrypt 16 bytes | 394.9 ± 0.08 ns | 10.31 ± 0.001 ns |
| Encrypt 32 bytes | 717.9 ± 0.3 ns | 11.73 ± 0.01 ns |
| Decrypt 32 bytes | 395.6 ± 0.07 ns | 11.53 ± 0.002 ns |
| Encrypt 64 bytes | 1,425 ± 0.3 ns | 24.95 ± 0.02 ns |
| Decrypt 64 bytes | 395.7 ± 0.1 ns | 14.03 ± 0.05 ns |
| Encrypt 16,384 bytes | 361.9 ± 0.05 µs | 9.644 ± 0.002 µs |
| Decrypt 16,384 bytes | 96.67 ± 0.02 µs | 2.533 ± 0.002 µs |

For 32 bytes under a fresh key, the default Arm backend took 96.08 ± 0.17 ns
with `encrypt_once_detached` against 108.3 ± 0.04 ns for constructing
a reusable GCM key and encrypting once. The hosted machine is shared and
its processor model is unrecorded. The times describe this run alone.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread and the default `x86-64` target. Other
work loaded it heavily, with a load average of 45 to 55, so a figure on an idle machine
is lower. The columns ran one after the other. The program calls the public operations
and compares their results with those of the portable form before it counts. The counts
are those of `perf stat -e cycles:u,instructions:u`. The 256-bit column comes from a
build in which the 512-bit kernel is never chosen.

The WebAssembly figures are for `wasm32-unknown-unknown` in the Node.js that reports
`v27.0.0-alpha.0.5.0`, with the flags `--single-threaded --no-liftoff
--no-wasm-tier-up --no-wasm-dynamic-tiering`.

The benchmark of the crate times every backend of the processor in nanoseconds:

```sh
make bench CRATE=thin-rust-aes
```

### Short GCM-SIV seals across processes

In [GCM-SIV sealing](https://www.rfc-editor.org/rfc/rfc8452#section-4),
the tag is ready before counter mode starts. A 256-bit VAES register
holds two blocks. The hash uses six registers per pass. Applying that
limit to counter mode splits 256 bytes into a 192-byte pass and four
blocks on narrow registers. For whole groups of 256 bytes, counter
mode uses eight registers per pass and avoids that second set of
rounds. Other lengths retain the six-register loop. This keeps the
table of powers at twelve blocks.

On the Ryzen above, a 256-byte seal with a reused key retired 970
instructions per call against 1,072 with six registers. At 1,024 bytes
the counts were 1,650 and 1,757. Each count is the median of nine
processes with 120,000 calls each, including process overhead, from
`perf stat -e instructions:u`.

The table gives time per call divided by the time for `purrdf-aes`
5.1.3 on the same input. Each cell gives the median and range of
40 process medians. All builds use release settings, the native CPU
and one thread pinned to logical CPU 14. The native comparison disables
selection of the 512-bit kernel in the measurement build only. The
last row uses the normal selection with AVX-512F off. All three use
`thin-rust-aes` without default features.

| Counter mode | Reused key | Fresh key |
| --- | ---: | ---: |
| Six registers, 0.1.1 | 0.990 (0.972 to 1.012) | 0.954 (0.930 to 1.002) |
| Eight registers, native | 0.963 (0.941 to 0.999) | 0.934 (0.921 to 0.973) |
| Eight registers, AVX-512F off | 0.931 (0.883 to 1.034) | 0.922 (0.876 to 1.053) |

Each process checks the ciphertext and detached tag against the
reference before timing. Use 256 bytes, empty associated data and
synthetic inputs. After eight warmup pairs, alternate the order of
the two implementations for 1,201 pairs of 200 calls. Take the median
of the paired ratios. A fresh key includes construction in each call.

The six-register split explains the extra instructions. It does not
establish why five of eight earlier native runs took 1.45 to 1.60 times
the reference time. In 51 replays of that executable, the reused-key
ratio ranged from 0.946 to 1.018. The earlier slow group did not recur
in either version. Absolute times vary with load.

To time the public call alone, build once and run the same executable
for each sample. The crate benchmark checks the portable result.

```sh
RUSTFLAGS='-C target-cpu=native -C target-feature=-avx512f' \
  cargo bench --locked --no-default-features -p thin-rust-aes \
  --bench thin-rust-aes-baseline -- 'gcm-siv seal 256/x86-vaes'
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero.
- On x86-64 an `Aes256Gcm` takes 504 bytes. Both `Aes256GcmSiv` and
  `Aes256Cbc` take 248 bytes for every backend. Keeping a second CBC
  schedule cost 240 more bytes. In paired builds of the 512-bit backend
  it took 49.9 ns to construct the key against 20.2 ns with one schedule.
  Decrypting 32 bytes took 24.0 ns against 17.1 ns. Derive the inverse
  round keys in registers as each group needs them.
- With 16 code generation units and LTO off, the CBC function's own stack
  frame was 344 bytes in portable Rust, 232 for AES-NI, 584 for 256-bit
  VAES and 248 for 512-bit VAES. These are individual frame sizes, excluding
  callees and caller storage. Measure the library with `cargo rustc --release
  --locked -p thin-rust-aes --lib -- -Zemit-stack-sizes -Clinker-plugin-lto=no
  -Ccodegen-units=16` and read the archive with `llvm-readobj --stack-sizes
  --demangle`.
- There is no table. The ciphertext takes the place of the text, and the tag comes
  back by value.

## Trade-offs

- The portable form pays for a time that depends on no secret. A table would take fewer
  operations and show secret bytes through the cache.
- Up to three blocks and the block for the tag cost the portable form one pass of four,
  so a message of 16 bytes costs nearly as much there as one of 48.
- A reusable GCM key computes the powers of the hash key for a whole pass. That is most of
  its 250 to 278 cycles in the kernels, and a key that seals one short message does not
  get them back.
- The end of a text that does not fill a pass costs more for each byte. With 512 bits,
  GCM seals 120 bytes in 212 cycles and 200 bytes in 233, against 161 for 256 bytes in
  the same run.
- GCM-SIV survives a repeated nonce and pays with a key expansion for each message and a
  second pass when it seals. At 16 bytes that is 271 cycles against 99 for GCM.
- An opening decrypts and hashes in one pass, so the buffer holds text that is not
  authenticated until the call returns.
