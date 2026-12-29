<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-xxh64

Hash many suffixes against a common `XXH64` prefix.

Feed the shared prefix once and call `finish_with` for each final slice. A
prefix ending on a 32-byte stripe boundary avoids a boundary copy. A partial
stripe needs at most 32 bytes of scratch.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
