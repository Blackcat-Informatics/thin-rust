<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-crc32

Combine CRC-32 checksums of independently processed chunks.

Keep one `Crc32Combiner` for repeated joins with the same suffix length. For
the final short chunk, switch to `Crc32::combine` and pass its actual byte
count. Combine chunks in message order.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
