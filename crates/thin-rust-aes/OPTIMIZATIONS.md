<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-aes`

The processor instructions decide the speed: with them a long message takes about
a cycle or less for each byte, and without them about 23. See the [README](README.md) for the
modes.

## Automatic

- `new` takes the fastest backend of the processor, once for the key. No later call
  asks again.
- With `std` the standard library detects the instructions at run time.
- Text goes through the cipher and the hash in one pass over the buffer, except where
  GCM-SIV seals: its tag must be known before the first byte is encrypted.
- The kernels start 8, 12 or 16 blocks side by side. The hash sums the products of a
  pass and reduces the sum once.
- The portable form encrypts 16 blocks in one pass of bit planes.
- GCM-SIV computes only as many powers of its hash key as the message needs.

## Opt-in

- Keep one `Aes256Gcm` or `Aes256GcmSiv` for all messages under a key. A new
  GCM key costs more than sealing 16 bytes.
- Without `std`, state the instructions in the build target, as with
  `-C target-cpu=native`. Otherwise that build takes the portable form, also on a
  processor that has them.
- Build for WebAssembly with `-C target-feature=+simd128`. The compiler then uses
  vectors in the portable form: a long message retires 25 percent fewer instructions.
- Take GCM in place of GCM-SIV for short messages where a nonce cannot repeat. At 16
  bytes it takes 34 to 54 percent of the cycles with the instructions.

## Maximum throughput

A figure is the number of user-mode cycles for one call: the median of nine differences
between a run and a run with half as many calls. The brackets hold the second lowest and
the second highest of the nine. The associated data are empty. An opening succeeds, and
its figure holds the copy of the ciphertext into the buffer before it.

| Work | Portable | `X86Aesni` | `X86Vaes`, 256 bits | `X86Vaes`, 512 bits |
| --- | --- | --- | --- | --- |
| GCM, seal, 16 bytes | 3,367 (2,933 to 3,556) | 132 (123 to 160) | 189 (148 to 200) | 166 (138 to 203) |
| GCM, open, 16 bytes | 3,428 (3,160 to 3,590) | 197 (175 to 234) | 182 (155 to 190) | 161 (105 to 219) |
| GCM-SIV, seal, 16 bytes | 8,416 (7,762 to 9,170) | 390 (356 to 397) | 388 (374 to 415) | 422 (402 to 480) |
| GCM-SIV, open, 16 bytes | 8,238 (7,903 to 9,074) | 362 (336 to 426) | 412 (392 to 433) | 388 (354 to 418) |
| GCM, seal, 256 bytes | 8,010 (7,543 to 8,988) | 298 (269 to 335) | 298 (251 to 416) | 122 (115 to 174) |
| GCM, open, 256 bytes | 7,983 (7,477 to 8,932) | 343 (326 to 446) | 330 (321 to 407) | 169 (134 to 281) |
| GCM-SIV, seal, 256 bytes | 13,252 (11,778 to 13,923) | 620 (578 to 681) | 689 (611 to 731) | 532 (518 to 540) |
| GCM-SIV, open, 256 bytes | 13,640 (13,108 to 14,425) | 632 (582 to 690) | 637 (541 to 725) | 560 (533 to 581) |
| GCM, seal, 1,400 bytes | 36,061 (35,105 to 38,081) | 1,353 (1,239 to 1,577) | 973 (870 to 1,098) | 661 (631 to 736) |
| GCM, open, 1,400 bytes | 35,556 (32,380 to 36,807) | 1,599 (1,440 to 1,695) | 1,005 (855 to 1,108) | 592 (535 to 660) |
| GCM-SIV, seal, 1,400 bytes | 42,745 (37,696 to 46,938) | 1,942 (1,792 to 2,054) | 1,439 (1,340 to 1,603) | 1,019 (947 to 1,121) |
| GCM-SIV, open, 1,400 bytes | 40,870 (38,522 to 43,461) | 1,731 (1,599 to 1,902) | 1,418 (1,310 to 1,456) | 1,098 (1,021 to 1,159) |
| GCM, seal, 16,384 bytes | 379,264 (359,776 to 399,854) | 15,013 (14,356 to 15,354) | 9,406 (8,828 to 10,111) | 5,170 (5,116 to 5,285) |
| GCM, open, 16,384 bytes | 375,486 (352,101 to 428,863) | 16,537 (14,536 to 18,725) | 8,888 (8,280 to 9,822) | 4,431 (4,224 to 5,102) |
| GCM-SIV, seal, 16,384 bytes | 383,885 (345,262 to 415,872) | 17,406 (16,354 to 17,718) | 10,466 (9,518 to 11,112) | 5,024 (4,790 to 5,073) |
| GCM-SIV, open, 16,384 bytes | 387,172 (379,182 to 405,347) | 16,026 (14,492 to 16,356) | 9,950 (9,689 to 10,470) | 5,620 (5,357 to 5,745) |
| GCM, new key | 3,816 (3,646 to 4,436) | 279 (237 to 296) | 333 (295 to 368) | 419 (401 to 483) |
| GCM-SIV, new key | 2,289 (2,014 to 2,620) | 128 (84 to 170) | 146 (115 to 149) | 128 (120 to 182) |

At 16,384 bytes, against the backend one column to the left:

- `X86Aesni` takes 1/22 to 1/25 of the cycles of the portable form.
- `X86Vaes` with 256 bits takes 54 to 63 percent of the cycles of `X86Aesni`.
- `X86Vaes` with 512 bits takes 48 to 56 percent of the cycles with 256 bits.

At 16 bytes the wider vectors gain nothing. `X86Vaes` with 512 bits took 26 percent more
cycles than `X86Aesni` to seal with GCM, 18 percent fewer to open, and 7 to 8 percent
more with GCM-SIV. The brackets of the first two overlap. `new` takes `X86Vaes` all the
same. A program that sends nothing but such messages can name `X86Aesni`.

### WebAssembly

The WebAssembly build has the portable form alone.

| Work | WebAssembly | WebAssembly with `simd128` |
| --- | --- | --- |
| GCM, seal, 16 bytes | 3,722 (3,446 to 4,775) | 4,790 (3,897 to 5,348) |
| GCM, open, 16 bytes | 3,932 (3,602 to 4,985) | 4,867 (4,663 to 5,131) |
| GCM-SIV, seal, 16 bytes | 12,708 (12,436 to 13,595) | 12,615 (12,046 to 13,083) |
| GCM-SIV, open, 16 bytes | 12,551 (10,577 to 13,529) | 13,234 (12,775 to 13,474) |
| GCM, seal, 256 bytes | 11,479 (10,644 to 14,872) | 10,846 (8,875 to 12,133) |
| GCM, open, 256 bytes | 11,735 (9,569 to 13,851) | 11,722 (10,681 to 12,000) |
| GCM-SIV, seal, 256 bytes | 19,824 (18,927 to 22,228) | 18,360 (16,659 to 20,341) |
| GCM-SIV, open, 256 bytes | 18,222 (17,520 to 21,043) | 17,221 (15,441 to 19,043) |
| GCM, seal, 1,400 bytes | 56,187 (45,973 to 62,366) | 55,765 (52,880 to 58,714) |
| GCM, open, 1,400 bytes | 62,768 (60,299 to 68,209) | 54,015 (53,540 to 58,073) |
| GCM-SIV, seal, 1,400 bytes | 65,175 (59,839 to 70,682) | 57,561 (56,424 to 59,723) |
| GCM-SIV, open, 1,400 bytes | 58,340 (56,007 to 66,267) | 55,413 (48,718 to 67,380) |
| GCM, seal, 16,384 bytes | 586,977 (514,422 to 680,334) | 589,309 (538,554 to 617,914) |
| GCM, open, 16,384 bytes | 754,111 (640,907 to 787,534) | 545,151 (511,594 to 564,916) |
| GCM-SIV, seal, 16,384 bytes | 696,323 (658,890 to 738,732) | 534,897 (501,056 to 587,624) |
| GCM-SIV, open, 16,384 bytes | 725,857 (637,600 to 757,967) | 555,014 (478,585 to 576,995) |
| GCM, new key | 4,706 (3,404 to 5,585) | 5,497 (4,874 to 6,306) |
| GCM-SIV, new key | 3,392 (3,243 to 3,745) | 2,900 (2,714 to 3,467) |

A long message takes 1.5 to 2.0 times the cycles of the portable form in a native
build. The machine code comes from the runtime, so another one gives other figures.

### Retired instructions

The load of the machine moves the cycles and leaves these as they are.

| Work | Portable | `X86Aesni` | `X86Vaes`, 256 bits | `X86Vaes`, 512 bits | WebAssembly | WebAssembly with `simd128` |
| --- | --- | --- | --- | --- | --- | --- |
| GCM, seal, 16 bytes | 14,341 | 528 | 552 | 431 | 18,042 | 18,247 |
| GCM, open, 16 bytes | 14,446 | 638 | 649 | 534 | 18,235 | 18,444 |
| GCM-SIV, seal, 16 bytes | 39,266 | 915 | 904 | 786 | 47,724 | 47,711 |
| GCM-SIV, open, 16 bytes | 39,364 | 961 | 948 | 828 | 47,906 | 47,889 |
| GCM, seal, 256 bytes | 32,303 | 843 | 891 | 366 | 52,261 | 41,295 |
| GCM, open, 256 bytes | 32,414 | 1,081 | 1,001 | 483 | 52,456 | 41,471 |
| GCM-SIV, seal, 256 bytes | 57,267 | 1,513 | 1,590 | 1,248 | 81,150 | 69,964 |
| GCM-SIV, open, 256 bytes | 57,265 | 1,565 | 1,641 | 1,285 | 81,193 | 70,002 |
| GCM, seal, 1,400 bytes | 150,857 | 3,735 | 2,319 | 1,262 | 249,096 | 194,190 |
| GCM, open, 1,400 bytes | 151,054 | 4,554 | 2,544 | 1,479 | 249,340 | 194,425 |
| GCM-SIV, seal, 1,400 bytes | 175,814 | 4,321 | 2,925 | 2,098 | 273,851 | 218,695 |
| GCM-SIV, open, 1,400 bytes | 175,553 | 4,356 | 3,070 | 2,169 | 273,475 | 218,278 |
| GCM, seal, 16,384 bytes | 1,614,234 | 39,021 | 20,715 | 8,871 | 2,776,514 | 2,068,962 |
| GCM, open, 16,384 bytes | 1,615,182 | 47,843 | 22,101 | 10,075 | 2,777,496 | 2,070,067 |
| GCM-SIV, seal, 16,384 bytes | 1,640,016 | 38,683 | 19,734 | 9,249 | 2,748,802 | 2,041,543 |
| GCM-SIV, open, 16,384 bytes | 1,634,991 | 38,247 | 21,145 | 9,743 | 2,741,445 | 2,033,630 |
| GCM, new key | 18,242 | 563 | 585 | 933 | 22,968 | 22,724 |
| GCM-SIV, new key | 11,631 | 359 | 346 | 356 | 14,640 | 14,088 |

### 64-bit Arm

`Aarch64Aes` has no measurement and no gain is claimed for it. The CI job
`NEON kernels` compares it with the portable form on every change and times both.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread, with `opt-level = 3` and the default
`x86-64` target. Other work loaded it heavily, with a load average of 25 to 45, so a
figure on an idle machine is lower. The columns ran one after the other. The program
calls the public operations and compares their results with those of the portable form
before it counts. The counts are those of `perf stat -e cycles:u,instructions:u`. The
256-bit column comes from a build in which the 512-bit kernel is never chosen.

The WebAssembly figures are for `wasm32-unknown-unknown` in the Node.js that reports
`v27.0.0-alpha.0.5.0`, with the flags `--single-threaded --no-liftoff
--no-wasm-tier-up --no-wasm-dynamic-tiering`.

The benchmark of the crate times every backend of the processor in nanoseconds:

```sh
make bench CRATE=thin-rust-aes
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero.
- On x86-64 an `Aes256Gcm` takes 1,024 bytes and an `Aes256GcmSiv` 976, for every
  backend. The portable schedule is the largest form.
- There is no table. The ciphertext takes the place of the text, and the tag comes
  back by value.

## Trade-offs

- The portable form pays for a time that depends on no secret. A table would take fewer
  operations and show secret bytes through the cache.
- Up to four blocks cost the portable form one pass, so a message of 16 bytes costs
  nearly as much there as one of 64.
- The kernels encrypt a whole pass for the rest of a text. A message of a few blocks
  costs them hardly less than a pass.
- GCM-SIV survives a repeated nonce and pays with a key expansion for each message and a
  second pass when it seals.
- An opening decrypts and hashes in one pass, so the buffer holds text that is not
  authenticated until the call returns.
