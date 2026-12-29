<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-hex

Convert hexadecimal data in reusable buffers.

Use `encode_to_slice` or `decode_to_slice` for whole inputs. Keep a
`HexDecoder` across fragments when a pair can span two reads. Finish the
stream to detect a trailing unmatched digit.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
