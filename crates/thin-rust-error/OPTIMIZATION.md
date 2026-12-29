<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-error

Inspect structured errors without constructing a message first.

Visit the borrowed record when a caller needs only a code or field. Use
`render_into` for a bounded UTF-8 diagnostic. Keep the original error for
structured inspection if the text is truncated.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
