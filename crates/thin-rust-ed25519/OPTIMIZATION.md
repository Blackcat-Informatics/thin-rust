<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-ed25519

Reuse a decoded Ed25519 public key for strict verification.

For many signatures under one key, call `VerifyingKey::from_bytes` once and
reuse the result with `verify_strict`. Use `verify_encoded_strict` for a
single check when the key is still in its wire representation.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
