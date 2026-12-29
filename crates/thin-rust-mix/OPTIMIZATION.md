<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-mix

Fill reproducible streams without a temporary array of random words.

Use `splitmix64_at` for a draw at a particular index. For contiguous output,
fill the destination directly with `fill_splitmix64` or `fill_signed_unit`.
Partition independent work by draw index to preserve the sequence.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
