<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-aes

Seal or open AES-256 records in caller storage.

Use in-place calls when the tag follows the ciphertext and detached calls for
a separate tag. Keep a reusable key across records. Give each GCM seal a
unique nonce under that key. CBC requires whole blocks and separate
authentication by the protocol.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
