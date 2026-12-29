<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-mime-transfer

Base64 bodies of RFC 2045 section 6.8 and encoded words of RFC 2047, in caller
buffers. The crate uses [`thin-rust-base64`](../thin-rust-base64/README.md) for
the Base64 alphabet, allocates nothing and forbids unsafe code.
[`thin-rust-quoted-printable`](../thin-rust-quoted-printable/README.md) handles
quoted-printable bodies.

## Base64 bodies

- `encode_base64_body` writes lines of 76 characters separated by CRLF. No CRLF
  follows the last line. `base64_body_encoded_len` gives the exact length.
- `decode_base64_body` skips spaces, tabs and line breaks and reads lines of any
  length. `base64_body_decoded_len` checks a body and gives the exact length.
- The caller chooses what a character outside the alphabet means.
  `Foreign::Ignore` skips it, as RFC 2045 requires of decoding software.
  `Foreign::Refuse` rejects the body, which RFC 2045 allows because such a
  character probably shows a transmission error.
- Data after the padding, an incomplete last group and nonzero unused bits are
  refused. Offsets count every byte of the text, ignored ones included.

- The input of the writer is the canonical form. The caller converts the line
  breaks of text to CRLF first, as RFC 2045 requires.

## Encoded words

- `EncodedWord::parse` checks one whole word: a charset token, `B` or `Q` in
  either letter case, a nonempty text of printable ASCII without `?`, and at most
  75 characters. It borrows the charset and the text.
- `EncodedWord::decode_to_slice` reads the text. In a `Q` text, `_` is the byte
  0x20 and `=` takes two hex digits in either letter case. RFC 2047 recommends
  upper case and does not require it.
- `encode_word` writes one word. Its `Q` text uses only characters that a phrase
  allows, so the word is valid in every context that admits an encoded word.

## The caller's part

- **Context.** The caller finds words in a header and knows whether it reads a
  phrase, a comment or unstructured text. RFC 2047 section 5 allows fewer
  characters in a phrase or a comment; `EncodedWord::text` and
  `EncodedWord::text_offset` let the caller check them.
- **Adjacent words.** The caller drops white space between adjacent words and
  splits long text into words of whole characters.
- **Conversion.** The caller converts decoded bytes from the named charset.
- **Limits.** A word is at most 75 characters by RFC 2047. Bodies have no limit
  in this crate; the caller limits its input and sizes its buffers.

Every refusal is a typed error and writes nothing. A short output is refused
with the exact length that the result needs.

## Example

```sh
cargo run --example thin-rust-mime-transfer-portable
```
