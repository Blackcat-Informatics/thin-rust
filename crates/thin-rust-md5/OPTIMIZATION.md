<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-md5

Check legacy MD5 records split across buffers.

Use `digest_parts` on borrowed fragments in wire order. When many records
share a prefix, clone the state after absorbing that prefix. Restrict MD5 to
compatibility with existing formats.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
