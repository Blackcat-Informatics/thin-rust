<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-frame

Stream length-prefixed fields directly into a digest.

Use `frame_le_with` to pass the prefix and field to the same sink in order.
When the caller needs contiguous bytes, check each size with `frame_le_len`
before reserving space for the entire record.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
