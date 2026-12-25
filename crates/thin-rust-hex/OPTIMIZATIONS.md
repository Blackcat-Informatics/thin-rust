<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-hex`

The cost of a call is one pass over the bytes to render them, and two
passes over the digits to read them. See the [README](README.md) for the
items.

## Automatic

- An input of up to 32 bytes, the length of a SHA-256 digest, renders in a
  loop that is inlined at the call site.
- A longer input renders 16 bytes at a time on the first path the processor
  has. The standard library detects the features once, and each later call
  reads its stored answer.
- The portable loop has no branch and no table, so the compiler packs it
  into the vector instructions of the build target.
- A read checks all digits before it writes or allocates. A refusal on the
  first bad block of 16 digits ends the work there.

## Opt-in

- Use `encode_to_slice` and `decode_to_slice` with a buffer that you keep.
  They allocate nothing.
- Append to one string with `encode_into`, which reserves the room once.
- Write into formatted text with `Lower` and `Upper` in place of an owned
  string.
- Build WebAssembly with `-C target-feature=+simd128` for hosts that have
  vector instructions. WebAssembly has no detection at run time.
- Without the `std` feature, state the processor features in the build
  target. x86-64 enables SSSE3 from `x86-64-v2` on.

## Maximum throughput

These are medians in nanoseconds for one call, with the least and the
greatest of 25 batches in brackets. The build is release for the default
`x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Operation | 32 bytes | 256 bytes | 4096 bytes | 1 MiB |
| --- | --- | --- | --- | --- |
| Portable path | 9.9 (5.6 to 11.0) | 52 (49 to 65) | 661 (561 to 766) | 142,336 (136,872 to 185,338) |
| SSSE3 path | 8.1 (7.7 to 11.7) | 26 (25 to 32) | 298 (223 to 365) | 69,488 (56,414 to 90,643) |
| `encode_to_slice` | 7.8 (7.4 to 11.3) | 25 (24 to 46) | 341 (234 to 593) | 78,465 (56,557 to 96,179) |
| The same, then a UTF-8 check | 16.7 (16.1 to 17.5) | 52 (37 to 64) | 749 (438 to 970) | 163,783 (105,160 to 259,464) |
| `encode` | 16.0 (10.8 to 22.5) | 39 (27 to 49) | 387 (285 to 486) | 113,166 (86,892 to 146,464) |
| `encode_into` a new string | 30.1 (21.8 to 35.1) | 63 (55 to 82) | 534 (419 to 821) | 177,641 (106,778 to 262,779) |
| `decode_to_slice` | 16.1 (10.1 to 19.3) | 87 (74 to 97) | 1,285 (983 to 1,781) | 313,751 (265,012 to 384,750) |
| `decode` | 26.6 (21.0 to 30.9) | 98 (60 to 112) | 1,221 (992 to 1,524) | 347,249 (290,033 to 411,121) |

They show the gain of each unsafe block. The SSSE3 path takes about half
the time of the portable one from 256 bytes on. A form of `encode_to_slice`
without unsafe code checks the digits as UTF-8 and takes about twice the
time. A form of `encode` without unsafe code is `encode_into` a new string,
which takes 1.4 to 1.9 times as long.

A build for a newer processor narrows the gap, because the compiler packs
the portable loop into wider vectors. At 4096 bytes the portable path takes
223 ns and the SSSE3 path 252 ns with `x86-64-v3`, a difference below the
spread. With AVX-512, from `target-cpu=native` on this machine, they take
88 ns and 136 ns, so `HexBackend::Portable` is the faster choice there for
inputs from 4096 bytes up to the size of the caches.

In a WebAssembly build with `simd128`, run by Node.js 27, the
`i8x16.swizzle` path takes 298 ns for 4096 bytes and the portable path of
the same build 523 ns. For 1 MiB they take 144,566 ns and 203,167 ns. That
path contains no unsafe code. A caller outside the repository timed it from
JavaScript over 25 batches, startup excluded.

The NEON path is not measured, so it has no performance claim.

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the
machine busy during the runs, which widens the spread. Repeat the
measurement with the command below.

```sh
make bench CRATE=thin-rust-hex
```

The benchmark warms up, doubles the calls in a batch until it takes 4 ms and
then times 25 batches. It prints each path that the machine can run.

## Minimum memory

- Reading in place needs half the length of the text. `decoded_len` checks
  the text and gives the length first.
- `Lower` and `Upper` use 256 bytes of stack for a value of any length.
- An owned result takes one allocation of its exact size, and a refused
  read none. `tests/allocations.rs` holds these counts.
- `Digest32` is 32 bytes, where its text is 64.

## Trade-offs

- `decoded_len` followed by `decode_to_slice` checks the text twice. With a
  buffer of half the length of the text at hand, call `decode_to_slice`
  alone.
- A read makes two passes, so that a refusal leaves the output untouched.
- The paths are chosen by the processor and not by the build, so a build
  for AVX-512 still selects SSSE3 for long inputs. Name
  `HexBackend::Portable` to avoid it.
- The vector paths add one unsafe call, and text without a UTF-8 check two
  unsafe blocks. All three are in `src/kernel.rs`.
