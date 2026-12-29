<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-multiset

Update a multiset in batches and stream its preimage.

Use `insert_slice` or `remove_slice` for a batch so the population check runs
once. Use `try_sorted_preimage_with` for checked streaming and propagate any
sink failure before using the output.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
