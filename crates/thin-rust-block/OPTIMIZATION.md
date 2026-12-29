<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-block

Feed fragmented messages into a fixed-width compression loop.

Pass the borrowed pieces to `absorb_parts` and retain the partial block across
calls. Use `try_finish_within` when the padding width comes from input. A
refused width or length field leaves the bytes intact.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
