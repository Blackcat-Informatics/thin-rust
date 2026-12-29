<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-testkit

Test a streaming implementation at every two-part input boundary.

Use `check_splits` with a short fixture that puts a boundary inside a token or
record. Replaying the complete input for every split costs quadratic time.
Reserve large fixtures for selected boundaries.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
