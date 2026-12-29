<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-zstd

Bound memory and output for streaming Zstandard decompression.

Set both the window ceiling and the cumulative output limit. Allow for block
history, pending input and literals in addition to the window. Inspect the
frame before allocating when the input is untrusted.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
