<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-fixed-hash

Hash trusted byte keys for an in-memory lookup table.

Use `hash_terminal` when the whole key is available. For a binary deployed to
a known CPU, select its instruction set at build time. Keep runtime detection
for a binary shared across machines.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
