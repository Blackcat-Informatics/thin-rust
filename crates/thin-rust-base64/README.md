<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-base64

Strict base64 in two forms of RFC 4648: the standard alphabet with padding of
[section 4](https://www.rfc-editor.org/rfc/rfc4648#section-4), and the URL and
filename safe alphabet of
[section 5](https://www.rfc-editor.org/rfc/rfc4648#section-5) without padding,
which JSON Web Signature uses. It writes into a buffer the caller owns and
refuses a malformed text with the byte offset of the fault.

The only dependency is `thin-rust-error`. The crate links `core` only,
allocates nothing and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-base64 = "0.1.2"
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

The URL-safe form:

```rust
use thin_rust_base64::{decode_url_to_slice, encode_url_to_slice};

let header = br#"{"alg":"ES256"}"#;
let mut text = [0; 20];
assert_eq!(encode_url_to_slice(header, &mut text), Ok(20));
assert_eq!(&text, b"eyJhbGciOiJFUzI1NiJ9");

let mut bytes = [0; 15];
assert_eq!(decode_url_to_slice(&text, &mut bytes), Ok(15));
assert_eq!(&bytes, header);
```

## What it reads and writes

| Job | Padded, standard alphabet | Unpadded, URL-safe alphabet |
| --- | --- | --- |
| Size a text | `encoded_len` | `encoded_url_len` |
| Write | `encode_to_slice` | `encode_url_to_slice` |
| Check and size a read | `decoded_len` | `decoded_url_len` |
| Read a whole text | `decode_to_slice` | `decode_url_to_slice` |
| Read pieces | `Base64Decoder` | None |

In the standard form the caller states whether space, tab, carriage return and
line feed are skipped or refused. Padding is required, the unused bits of a
padded group are zero and nothing follows the padding. The URL-safe form
refuses `=`, `+`, `/` and white space, and the unused bits of a short last group
are zero. The writers add no line breaks. Padded text in the URL-safe alphabet
and unpadded text in the standard alphabet are not read.

Base64 is an encoding and hides nothing. No operation runs in constant time by
contract.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
