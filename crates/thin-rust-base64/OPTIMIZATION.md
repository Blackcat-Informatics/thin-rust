<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-base64

Encode and decode base64, padded or URL-safe unpadded, in caller buffers without
allocating.

Size the output with `encoded_len` or `decoded_len` and keep the buffer. Use
`decode_to_slice` for a text already in memory and `Base64Decoder` for one that
arrives in pieces, so that the pieces need no joining. State whether white space
is skipped or refused. For a URL, a file name or a JSON Web Signature, use the
`url` items, which write the form without a second pass over the text.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
