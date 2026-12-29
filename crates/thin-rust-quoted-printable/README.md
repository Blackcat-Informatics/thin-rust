<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-quoted-printable

Quoted-printable body encoding and decoding of RFC 2045 section 6.7, in caller
buffers. The crate has no dependencies, uses no allocation and forbids unsafe
code.

## Contract

- `encoded_len` and `decoded_len` return the exact length that the matching
  call writes.
- `encode_to_slice` writes CRLF as a hard break. Every other byte outside
  printable ASCII, and every `=`, is written as `=XX` with uppercase hex.
  Space and tab are written as themselves unless they end a line.
- Output lines have at most 76 characters, counting the `=` of a soft break.
- `decode_to_slice` removes a soft break `=CRLF` and removes space and tab
  before a hard CRLF as transport padding. Lowercase hex, a bare CR or LF, and
  a non-printable literal byte are refused with the byte offset.
- Every refusal is a `QuotedPrintableError`. A short output slice is refused
  with the length it needs.

## Limits

The codec imposes no size limit of its own. The caller sizes the buffers, and
the output of [`encoded_len`] and [`decoded_len`] states the size each
operation needs before it writes.

## Scope

Encoded words of RFC 2047 are not part of this crate. Their header-context
rules are not yet settled. Base64 and the MIME line rules that wrap a body
belong to the MIME layer, which uses `thin-rust-base64` for Base64.

## Example

```sh
cargo run --example thin-rust-quoted-printable-portable
```
