<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-quoted-printable

Quoted-printable body encoding and decoding of RFC 2045 section 6.7, in caller
buffers. The crate depends on `thin-rust-error` and `thin-rust-hex`, allocates nothing
and forbids unsafe code.

## Contract

- `encoded_len` and `decoded_len` return the exact length that the matching
  call writes. `encoded_len` returns `None` when that length exceeds `usize`.
- The caller states the content. In `Content::Text` a CRLF is a hard line break,
  so the caller first converts other line endings to CRLF. In `Content::Binary`
  each CR and LF is escaped, because RFC 2045 allows no hard line break there.
- `encode_to_slice` writes printable ASCII other than `=` as itself, and
  also space and tab inside a line. It writes every other byte as `=XX` with uppercase hex.
- Output lines have at most 76 characters, counting the `=` of a soft break.
- `decode_to_slice` removes soft breaks. It also removes spaces and tabs at the
  end of a line, at the end of the text and after the `=` of a soft break,
  because transport added them.
- Lowercase hex, a bare CR or LF, and any other byte outside printable ASCII are
  refused with the byte offset. RFC 2045 calls these forms illegal.
- A line longer than 76 characters is read.
- Every refusal is a `QuotedPrintableError` and writes nothing. A short output
  is refused with the exact length that the result needs.

## Limits

The codec has no size limit of its own. The caller limits its input and sizes
its buffers.

## Scope

[`thin-rust-mime-transfer`](../thin-rust-mime-transfer/README.md) reads and
writes Base64 bodies and the encoded words of RFC 2047.

## Example

```sh
cargo run --example thin-rust-quoted-printable-portable
```
