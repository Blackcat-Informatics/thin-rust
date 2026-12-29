<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-base64

Encode and decode padded base64 in caller buffers without allocating.

Size the output with `encoded_len` or `decoded_len` and keep the buffer. Use
`decode_to_slice` for a text already in memory and `Base64Decoder` for one that
arrives in pieces, so that the pieces need no joining. State whether white space
is skipped or refused.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
