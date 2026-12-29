<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-blake3

Choose a BLAKE3 hasher by input size and arrival pattern.

Call `hash` for a complete message. For records up to 1,024 bytes, use
`RecordHasher`. For long streams, feed `Hasher` slices of at least 16 KiB when
possible so it can process them directly.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
