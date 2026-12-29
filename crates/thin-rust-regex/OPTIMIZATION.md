<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-regex

Bound repeated regular expression searches and replacements.

Compile once and reuse capture locations. Set a work budget for the whole
search and a separate byte ceiling for replacement output. A refused
replacement preserves the original destination length.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
