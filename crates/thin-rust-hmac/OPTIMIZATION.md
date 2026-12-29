<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-hmac

Authenticate repeated messages under one HMAC-SHA256 key.

Call `finalize_reset` after each message to keep the prepared key for the next
one. For password derivation, provide the destination slice directly and allow
stack space for clearing working state.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
