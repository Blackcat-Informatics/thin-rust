<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-sha3

Reuse SHA-3 state and read consecutive SHAKE output slices.

For independent messages call `Sha3::finalize_reset` or
`Shake::finalize_into_reset`. For successive portions of one SHAKE output,
keep the same reader so the next slice continues where the previous one ended.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
