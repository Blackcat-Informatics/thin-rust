<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-hex`

The cost of a call is one pass over the bytes to render them, and two
passes over the digits to read them. See the [README](README.md) for the
items.

## Resources

Decode fragments into caller storage with `HexDecoder`. A refused chunk leaves
state and output intact. Finish to detect a trailing digit.

## Automatic

- An input of up to 32 bytes, the length of a SHA-256 digest, renders in a
  loop that is inlined at the call site.
- A longer input renders 32 bytes at a time with AVX2, or 16 at a time with
  SSSE3, NEON or `simd128`, on the first path the processor has. The
  standard library detects the features once, and each later call reads its
  stored answer.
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
- Take the digits of one byte with `byte_digits` or `byte_digits_upper`, as an
  escape writer does. They read the digit table twice. A call of
  `encode_upper_to_slice` for each byte took 1.6 times as long in the
  quoted-printable and `Q` encoders, as release builds on one pinned core of an
  x86-64 host.
- Build WebAssembly with `-C target-feature=+simd128` for hosts that have
  vector instructions. WebAssembly has no detection at run time.
- Without the `std` feature, state the processor features in the build
  target. x86-64 enables SSSE3 from `x86-64-v2` on and AVX2 from
  `x86-64-v3` on.

## Maximum throughput

These are medians in nanoseconds for one call, with the least and the
greatest of 25 batches in brackets. The build is release for the default
`x86-64` target, set with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Operation | 32 bytes | 33 bytes | 64 bytes | 256 bytes | 4096 bytes | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| Portable path | 7.9 (5.6 to 11.0) | 10.2 (6.4 to 13.1) | 15.1 (10.9 to 17.5) | 52 (45 to 56) | 655 (546 to 827) | 177,921 (137,514 to 205,666) |
| SSSE3 path | 5.7 (4.4 to 9.8) | 7.6 (5.4 to 11.7) | 11.5 (6.2 to 12.3) | 26 (14 to 27) | 323 (225 to 356) | 77,340 (56,033 to 82,245) |
| AVX2 path | 9.0 (8.2 to 9.9) | 9.5 (5.7 to 25.2) | 9.3 (5.0 to 10.3) | 17 (12 to 18) | 143 (107 to 162) | 44,727 (40,958 to 46,572) |
| `encode_to_slice` | 7.8 (5.1 to 9.2) | 8.7 (5.7 to 12.1) | 11.2 (7.9 to 11.3) | 20 (14 to 22) | 123 (103 to 168) | 45,218 (42,716 to 47,127) |
| The same, then a UTF-8 check | 18.1 (9.5 to 18.8) | 22.0 (15.5 to 23.3) | 22.8 (11.5 to 24.2) | 45 (24 to 47) | 440 (312 to 587) | 121,657 (93,764 to 142,745) |
| `encode` | 20.1 (11.1 to 20.9) | 23.7 (12.5 to 24.5) | 21.8 (12.3 to 23.8) | 32 (30 to 34) | 246 (192 to 268) | 74,433 (67,511 to 78,947) |
| `encode_into` a new string | 32.3 (26.0 to 34.5) | 34.3 (20.9 to 36.9) | 33.2 (24.5 to 33.8) | 57 (32 to 63) | 626 (374 to 678) | 139,103 (100,857 to 163,742) |
| `decode_to_slice` | 14.4 (13.8 to 16.3) | 17.9 (10.3 to 20.4) | 24.8 (15.1 to 26.5) | 68 (58 to 95) | 1,308 (1,110 to 1,365) | 315,064 (254,491 to 334,237) |
| `decode` | 26.4 (24.7 to 29.0) | 28.5 (18.1 to 32.8) | 37.0 (21.6 to 41.1) | 86 (59 to 102) | 1,316 (1,247 to 1,437) | 332,335 (242,617 to 342,508) |

They show the gain of each unsafe block on this machine. From 256 bytes on,
the SSSE3 path takes about half the time of the portable one, and the AVX2
path a third to a fifth. A form of `encode_to_slice` without the unsafe block
in `encode_text` checks the digits as UTF-8 and takes 2.0 to 3.6 times as
long. A form of `encode` without the block in `encode_string` is `encode_into`
a new string. In this table its median is 1.4 to 2.5 times as long, with a
gain at each length. The batches of the two overlap at 33 and 256 bytes.

A build for a newer processor packs the portable loop into wider vectors.
These are the medians in nanoseconds for each path in such builds on the
same machine. `native` is the build for its own processor.

| `target-cpu` | Input | Portable | SSSE3 | AVX2 |
| --- | --- | --- | --- | --- |
| `x86-64-v3` | 256 bytes | 22 | 24 | 20 |
| `x86-64-v3` | 4096 bytes | 236 | 218 | 152 |
| `x86-64-v3` | 1 MiB | 60,154 | 60,178 | 43,156 |
| `x86-64-v4` | 256 bytes | 23 | 24 | 20 |
| `x86-64-v4` | 4096 bytes | 245 | 200 | 118 |
| `x86-64-v4` | 1 MiB | 56,644 | 60,109 | 41,952 |
| `native` | 256 bytes | 11 | 20 | 16 |
| `native` | 4096 bytes | 123 | 167 | 113 |
| `native` | 1 MiB | 44,254 | 44,963 | 45,021 |

In these builds the SSSE3 path has no certain gain over the portable loop.
They never select it, because each enables AVX2 and the AVX2 path comes
first. That path leads in the first two builds.

In a WebAssembly build with `simd128`, run by Node.js 27, the
`i8x16.swizzle` path takes 298 ns for 4096 bytes and the portable path of
the same build 523 ns. For 1 MiB they take 144,566 ns and 203,167 ns. That
path contains no unsafe code. A caller outside the repository timed it from
JavaScript over 25 batches, startup excluded.

A WebAssembly build contains no unsafe code at all. The forms that return
text, such as `encode_to_slice`, `Lower` and `encode`, check their digits
as UTF-8 there before they hand them out. That cost is not measured.

On a hosted 64-bit Arm runner (`ubuntu-24.04-arm`), the NEON path takes
18 ns for 256 bytes, 266 ns for 4096 bytes and 68,758 ns for 1 MiB. The
portable path of the same build takes 31 ns, 490 ns and 127,596 ns. The
CI job `NEON kernels` repeats the measurement.

The block in `encode_string` has no gain at every length on that runner.
These are the medians in nanoseconds of `encode` and of `encode_into` a new
string.

| Operation | 32 bytes | 33 bytes | 64 bytes | 256 bytes | 4096 bytes | 1 MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `encode` | 23.1 | 26.1 | 37.4 | 50.5 | 335 | 95,078 |
| `encode_into` a new string | 27.4 | 31.0 | 31.5 | 49.5 | 479 | 145,602 |

`encode` is faster at 32 and 33 bytes, slower at 64 and 256 bytes, and
faster again from 4096 bytes up. The block in `encode_text` gains at each of
these lengths: the UTF-8 check makes `encode_to_slice` take 1.5 to 2.2 times
as long.

The machine is an AMD Ryzen AI Max+ 395 with 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread. Other work kept the
machine busy during the runs, which widens the spread. Repeat the
measurement with the command below.

```sh
make bench CRATE=thin-rust-hex
```

The benchmark warms up, doubles the calls in a batch until it takes 4 ms and
then times 25 batches. It prints each path that the machine can run.

### Repeated string append

For an empty string with room for the result, the table gives median
nanoseconds per lowercase append, with the minimum and maximum.

| Input bytes | 128-byte chunks in 0.1.0 | 512-byte chunks from 256 bytes |
| ---: | ---: | ---: |
| 32 | 19.6 (14.2 to 21.0) | 20.1 (19.7 to 21.1) |
| 256 | 50.5 (50.0 to 51.0) | 48.6 (48.2 to 74.0) |
| 4,096 | 779.7 (766.7 to 790.9) | 388.7 (385.3 to 406.4) |
| 1,048,576 | 175,850 (174,273 to 178,840) | 88,450 (87,933 to 153,159) |

The caller clears the string and appends bytes counting from zero modulo
256. It checks the result after each batch. Two warm-ups precede seven
batches of 8,000,000 divided by the input length, rounded down and clamped
to 16 through 30,000 calls. One thread runs on a busy Ryzen AI Max+ 395,
93 GiB, x86-64 Linux, Rust `1.103.0-nightly` (`47a8f579a`), optimization
level 3 with default target features and the workspace dependencies.
The short path is unchanged. With 512-byte chunks, selecting the encoder
once for 4,096 bytes gave 359 ns against 394 ns for selection per chunk
in this run. An earlier run gave 244 ns against 215 ns. The dispatch
choice stays with each chunk because the advantage changed direction.
Doubling scratch to 2,048 bytes helped the longest inputs but cost more at
256 bytes. The formatter keeps its smaller buffer.

## Minimum memory

- `decode_in_place` compacts pairs into a disposable byte slice. It needs
  no additional output buffer. Use `decode_canonical_in_place` to require
  lowercase. A refusal preserves the entire slice.
- `decoded_bytes` and `decoded_bytes_canonical` check once. Get the exact
  length from the iterator before extending a vector or reading a prefix.
- A long string append uses 1,024 bytes of scratch for 512 input bytes at
  a time. Inputs shorter than 256 bytes use the formatting buffer.
- `Lower` and `Upper` use 256 bytes of stack for a value of any length.
- A returned `String` or `Vec` takes one allocation of its exact size, and a
  refused read none. `encode_into` takes at most one, which can be larger
  than the text. `tests/allocations.rs` holds the counts.
- `Digest32` is 32 bytes, where its text is 64.

In separate thread windows on the append comparison host, decoding
`ab` repeated 1, 32 or 4,096 times with `decode` requested and retained
1, 32 or 4,096 bytes in one call. In each case `decode_to_slice`, consuming
`decoded_bytes`, and `decode_in_place` each recorded zero calls, zero
requested bytes and zero retained bytes. `thin-rust-alloc-probe` excludes
fixture and buffer setup from these counts.

## Trade-offs

- `decoded_len` followed by `decode_to_slice` checks the text twice. With a
  buffer of half the length of the text at hand, call `decode_to_slice`
  alone.
- A read makes two passes, so that a refusal leaves the output untouched.
- Selection takes the widest vector path that the processor has. A build
  tuned for a processor with 512-bit vectors is the exception to its gain:
  the portable path is 5 ns faster there at 256 bytes, and the two are equal
  within the spread from 4096 bytes on. The build target's features do not
  tell that processor from `x86-64-v4`, where the AVX2 path takes half the
  time at 4096 bytes.
- On a native target the hardware paths add one unsafe call, and text
  without a UTF-8 check two unsafe blocks. All three are in `src/kernel.rs`.
