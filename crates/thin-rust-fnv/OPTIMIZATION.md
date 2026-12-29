<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-fnv

Reuse a common prefix across FNV hashes of related names.

Use `fold_parts` for fragments of a single name and `fold_many` for
independent names with a shared prefix. Group equal lengths where practical.
Compare the original names to resolve collisions.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
