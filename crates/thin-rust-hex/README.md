<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-hex

Strict hexadecimal rendering and reading, the base16 of
[RFC 4648, section 8](https://www.rfc-editor.org/rfc/rfc4648#section-8). It
writes into a buffer the caller owns, refuses anything that is not a digit
and says where. It also reads single digits and holds a 32-byte digest as a
value.

The only dependency is `thin-rust-error`. The crate builds for
`wasm32-unknown-unknown`, and without its default feature for targets that
have `core` only.

```toml
[dependencies]
thin-rust-hex = "0.1.2"
```

## Example

```rust
use thin_rust_hex::{HexError, Lower, decode, decode_to_slice, encode, encode_to_slice};

// In buffers the caller owns, without an allocation.
let mut digits = [0; 8];
assert_eq!(encode_to_slice(&[0xc3, 0xa9, 0x00, 0xff], &mut digits), Ok("c3a900ff"));
let mut bytes = [0; 4];
assert_eq!(decode_to_slice("C3a900FF", &mut bytes), Ok(4));
assert_eq!(bytes, [0xc3, 0xa9, 0x00, 0xff]);

// A refusal is a value with the offset of the fault, and writes nothing.
let refused = decode_to_slice("c3:9", &mut bytes);
assert_eq!(refused, Err(HexError::InvalidDigit { offset: 2, byte: b':' }));
assert_eq!(bytes, [0xc3, 0xa9, 0x00, 0xff]);

// Inside other text.
assert_eq!(format!("sha256:{}", Lower(&[0xab, 0x01])), "sha256:ab01");

// As owned values, with the `std` feature.
assert_eq!(encode(b"foobar"), "666f6f626172");
assert_eq!(decode("666F6F"), Ok(b"foo".to_vec()));
```

## What it reads and writes

| Job | Items | Letters |
| --- | --- | --- |
| Render | `encode_to_slice`, `byte_digits`, `Lower`, `encode`, `encode_into` | `a` to `f` |
| Render | `encode_upper_to_slice`, `byte_digits_upper`, `Upper`, `encode_upper`, `encode_upper_into` | `A` to `F` |
| Read | `decode_to_slice`, `decoded_len`, `decode_32`, `nibble`, `parse_u32`, `decode` | Either case |
| Read fragments | `HexDecoder::new`, `HexDecoder::canonical` | Either case, lowercase only respectively |
| Read one spelling | `decode_canonical_to_slice`, `decode_32_canonical`, `nibble_canonical`, `decode_canonical` | `a` to `f` alone |
| Validate and iterate | `decoded_bytes`, `decoded_bytes_canonical` | Either case, lowercase only respectively |
| Compact in place | `decode_in_place`, `decode_canonical_in_place` | Either case, lowercase only respectively |
| Hold a 32-byte digest | `Digest32` | Renders and reads `a` to `f` alone |

A byte is two digits, high half first. No sign, prefix, white space or
separator is accepted. `parse_u32` reads one number of any length with
leading zeros and refuses a value above `u32::MAX`.

The iterators check the entire string before returning. Use `len()` for
the exact number of bytes still to read. In-place decoding takes a mutable
byte slice and returns the decoded prefix. Its second half keeps the
original digits. A refusal leaves the whole buffer unchanged.

## Decode a stream

Use `HexDecoder::new` for either case or `HexDecoder::canonical` for
lowercase only. Pass arbitrary byte chunks to `feed` with space for the
pairs completed in that call. A refusal leaves both the state and the
destination unchanged. Retry with a corrected chunk or a larger buffer.
Call `finish` to detect a trailing unpaired digit.

## Refusals

`HexError` names what is wrong, and `HexError::offset` says where. It
implements `StructuredError` with these codes.

| Code | Fields | Offset |
| --- | --- | --- |
| `hex-length-overflow` | `offset` | `usize::MAX` when the stream length overflows |
| `hex-odd-length` | `len`, `offset` | The last byte of the text, which has no partner |
| `hex-invalid-digit` | `offset`, `byte` | The first byte of the text that is not a digit |
| `hex-output-too-short` | `needed`, `available`, `offset` | The first byte that the output lacks |

Whole inputs are checked in that order. A stream checks the cumulative
length first, then digits and output space. A bad digit is reported
immediately, even in an odd chunk. Digit offsets are absolute and short
output offsets refer to the current destination. A refused call writes
nothing.
`decode_32`, `Digest32::from_hex`, `nibble` and `parse_u32` answer `None`
instead.

## The `std` feature

| Form | Dependency line | Holds |
| --- | --- | --- |
| Default | `thin-rust-hex = "0.1.2"` | Everything |
| `core` only | `thin-rust-hex = { version = "0.1.2", default-features = false }` | Everything but the items below |

The feature adds the owned forms `encode`, `encode_upper`, `encode_into`,
`encode_upper_into`, `decode`, `decode_canonical` and `Digest32::to_hex`.
With it, the crate asks the processor which vector instructions it has.
Without it, the crate uses those that the build target enables. The feature
changes no other item and no result.

## Cost

- The items that take a buffer, a digit or a formatter allocate nothing.
- A returned `String` or `Vec` is one allocation of its exact size. A refused
  text allocates nothing.
- `encode_into` and `encode_upper_into` reserve the room once. They make at
  most one allocation, which can be larger than the text, and none when the
  string has the room.
- An input of up to 32 bytes renders inline. A longer one runs on the first
  path the processor has: AVX2 and then SSSE3 on x86-64, NEON on 64-bit Arm,
  `simd128` in a WebAssembly build that enables it, or portable code.
  `HexBackend` names the paths and forces one. It can gain paths, so a `match`
  on it needs a wildcard arm.
- The crate reads no environment variable, and does not promise constant
  time.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## Unsafe code

One private module, `src/kernel.rs`, contains the vector instructions and
the only unsafe code. Each block has its proof beside it. The portable path
is built on every target, and the tests compare each vector path with it.
