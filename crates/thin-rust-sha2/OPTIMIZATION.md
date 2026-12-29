<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-sha2

Batch SHA-256 records without assembling multipart messages.

Use `Sha256::digest_many` for complete slices. For short fragmented inputs
reuse a `Sha256Batch` and budget just over 8 KiB of inline storage. Use an
ordinary streaming hasher for one long message.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
