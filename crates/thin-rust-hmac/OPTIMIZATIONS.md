<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-hmac`

The cost is that of the compressions of SHA-256. A short message under a new key takes
four, under a key already taken in two, and one iteration of PBKDF2 takes two. See the
[README](README.md) for the functions.

## Automatic

- With `std` the hash runs on the SHA-256 instructions of the processor where it has
  them, found at run time by `thin-rust-sha2`.
- `pbkdf2` takes in the password once. It keeps the two hash states behind the padded
  key and copies them for each iteration, which saves two of four compressions.
- The salt is taken in once, however many blocks the output has.
- Whole blocks of a message are read where they lie.

## Opt-in

- Keep an `Hmac` that has the key and no message, and clone it for each message. At
  32 bytes that takes about half the instructions of `hmac`. Each move of the value can
  leave a copy of its keyed states on the stack, which `hmac` does not.
- Ask `pbkdf2` for at most 32 bytes. Each further block repeats all iterations, and an
  opponent who can test a guess on the first block does not pay for the others. Where
  more key material is needed, derive it from those 32 bytes with `hmac` and a
  different label for each key.
- Without `std`, state the instructions in the build target, such as
  `-C target-feature=+sha,+sse4.1,+ssse3` for x86-64 or `-C target-feature=+sha2` for
  64-bit Arm. Otherwise that build takes the portable path.

## Maximum throughput

A figure is the difference between a run and a run with half as many calls, for each
call: the median of nine. The key and the password have 32 bytes. The last row is the
hash of a long message, for each 128 bytes of it, and stands for two compressions with
nothing around them.

### Retired instructions

The load of the machine leaves these nearly as they are. They spread by less than
0.2 percent.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 1,444 | 16,560 | 21,004 |
| `hmac`, 256 bytes | 2,103 | 32,356 | 39,698 |
| `hmac`, 1,024 bytes | 3,963 | 79,492 | 95,636 |
| `hmac`, 16,384 bytes | 41,163 | 1,022,212 | 1,214,226 |
| Cloned `Hmac`, 32 bytes | 757 | 8,393 | 10,518 |
| Cloned `Hmac`, 256 bytes | 1,416 | 24,189 | 29,216 |
| Cloned `Hmac`, 1,024 bytes | 3,276 | 71,325 | 85,139 |
| Cloned `Hmac`, 16,384 bytes | 40,476 | 1,014,045 | 1,203,727 |
| `pbkdf2`, one iteration | 693 | 8,329 | 10,584 |
| Two compressions within a long message | 314 | 7,860 | 9,326 |

On the portable path an iteration takes 6 percent more instructions than two
compressions within a long message. With the SHA extensions, where the compressions are
short, the copies, the padding and the overwriting come to 55 percent of the
instructions.

### Cycles

User-mode cycles, with the second lowest and the second highest of the nine in
brackets.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 898 (858 to 915) | 4,135 (3,863 to 4,362) | 5,928 (5,258 to 6,176) |
| `hmac`, 256 bytes | 1,493 (1,457 to 1,575) | 7,890 (7,007 to 8,469) | 9,946 (8,994 to 10,718) |
| `hmac`, 1,024 bytes | 3,037 (2,996 to 3,074) | 18,246 (16,077 to 19,813) | 25,488 (23,426 to 26,714) |
| `hmac`, 16,384 bytes | 34,454 (34,067 to 34,654) | 226,695 (206,116 to 256,783) | 299,709 (283,172 to 338,811) |
| Cloned `Hmac`, 32 bytes | 511 (485 to 523) | 2,223 (1,898 to 2,417) | 2,549 (2,093 to 2,781) |
| Cloned `Hmac`, 256 bytes | 1,034 (1,022 to 1,082) | 5,796 (5,589 to 6,211) | 6,974 (6,373 to 8,158) |
| Cloned `Hmac`, 1,024 bytes | 2,630 (2,604 to 2,663) | 16,655 (15,773 to 17,211) | 18,338 (15,469 to 19,298) |
| Cloned `Hmac`, 16,384 bytes | 33,868 (33,734 to 35,345) | 237,785 (215,418 to 247,948) | 242,036 (233,788 to 273,484) |
| `pbkdf2`, one iteration | 462 (459 to 468) | 1,784 (1,674 to 2,044) | 2,654 (2,496 to 2,810) |
| Two compressions within a long message | 292 (282 to 296) | 1,710 (1,625 to 1,950) | 2,585 (2,134 to 2,988) |

### Nanoseconds

Processor time in the same form. The clock rate changed between rows and the last row
holds the time to fill its long message, so compare rows by their instructions or cycles.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 305 (294 to 319) | 1,414 (1,312 to 1,470) | 2,058 (1,816 to 2,100) |
| `hmac`, 256 bytes | 505 (481 to 536) | 2,724 (2,358 to 2,900) | 3,442 (3,131 to 3,615) |
| `hmac`, 1,024 bytes | 1,046 (997 to 1,060) | 6,221 (5,470 to 6,842) | 8,692 (8,300 to 9,312) |
| `hmac`, 16,384 bytes | 11,840 (11,530 to 12,155) | 61,980 (52,255 to 71,270) | 103,340 (97,620 to 118,315) |
| Cloned `Hmac`, 32 bytes | 177 (167 to 180) | 544 (412 to 618) | 752 (623 to 766) |
| Cloned `Hmac`, 256 bytes | 351 (347 to 376) | 1,423 (1,327 to 1,609) | 2,029 (1,361 to 2,235) |
| Cloned `Hmac`, 1,024 bytes | 890 (875 to 911) | 4,604 (3,906 to 5,770) | 4,799 (4,099 to 5,338) |
| Cloned `Hmac`, 16,384 bytes | 11,585 (11,415 to 11,695) | 80,155 (72,900 to 83,605) | 83,330 (78,260 to 111,000) |
| `pbkdf2`, one iteration | 157 (154 to 164) | 606 (579 to 693) | 926 (794 to 991) |
| Two compressions within a long message | 157 (143 to 168) | 624 (617 to 715) | 980 (741 to 1,069) |

With the SHA extensions 5000 iterations for 32 bytes take 754 µs in the benchmark of the
crate, the median of 25 samples.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread. Other work loaded it heavily, with a
load average of 50 to 65, so times on an idle machine are lower. The native build is
release for `RUSTFLAGS='-C target-cpu=x86-64'`, and the portable column is the same
build without `std`. The counts are those of
`perf stat -e instructions:u,cycles:u,task-clock:u`. The WebAssembly column is for
`wasm32-unknown-unknown` without vector instructions, in the Node.js that reports
`v27.0.0-alpha.0.5.0`, with the flags `--single-threaded --no-liftoff
--no-wasm-tier-up --no-wasm-dynamic-tiering`. Each run had a memory limit of 4 GiB.

The benchmark of the crate times the native operations:

```sh
RUSTFLAGS='-C target-cpu=x86-64' make bench CRATE=thin-rust-hmac
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero.
- An `Hmac` takes 240 bytes on x86-64. `pbkdf2` holds four of them at most, whatever
  the length of the output.
- The output of `pbkdf2` is written into the caller's slice block by block.

## Trade-offs

- Every copied state, digest and block is overwritten after use, in each iteration of
  PBKDF2 as well. That is part of the cost beside the compressions.
- The iterations of one block follow each other, and the blocks of an output are
  derived one after the other on one thread.
- An iteration count that suits a device with SHA-256 instructions takes about six times
  as long in WebAssembly. Choose it on the slowest device.
