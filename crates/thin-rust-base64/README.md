<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-base64

Strict base64, the standard alphabet with padding of
[RFC 4648, section 4](https://www.rfc-editor.org/rfc/rfc4648#section-4). It
writes into a buffer the caller owns, reads a text whole or in pieces and
refuses a malformed text with the byte offset of the fault.

The only dependency is `thin-rust-error`. The crate links `core` only,
allocates nothing and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-base64 = "0.1.0"
```

## Example

```rust
use thin_rust_base64::{Base64Error, Whitespace, decode_to_slice, encode_to_slice};

let mut text = [0; 8];
assert_eq!(encode_to_slice(b"foobar", &mut text), Ok(8));
assert_eq!(&text, b"Zm9vYmFy");

let mut bytes = [0; 6];
assert_eq!(decode_to_slice(b"Zm9v\r\nYmFy", Whitespace::Skip, &mut bytes), Ok(6));
assert_eq!(&bytes, b"foobar");

let refused = decode_to_slice(b"Zm9v\r\nYmFy", Whitespace::Refuse, &mut bytes);
assert_eq!(refused, Err(Base64Error::InvalidByte { offset: 4, byte: b'\r' }));
```

## What it reads and writes

| Job | Items |
| --- | --- |
| Size a text | `encoded_len` |
| Write | `encode_to_slice` |
| Check and size a read | `decoded_len` |
| Read a whole text | `decode_to_slice` |
| Read pieces | `Base64Decoder` |

The caller states whether space, tab, carriage return and line feed are
skipped or refused. Padding is required, the unused bits of a padded group are
zero and nothing follows the padding. The writer adds no line breaks. The
URL-safe alphabet of section 5 and unpadded text are not read.

Base64 is an encoding and hides nothing. No operation runs in constant time by
contract.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
