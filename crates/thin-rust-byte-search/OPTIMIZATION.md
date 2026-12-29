<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Choosing a byte search

Read this before tuning delimiter scans, control-byte checks or repeated byte-class lookups.

For line framing, use `find_byte` for LF or `find_byte2` if a lone CR
also ends a record. For two delimiters plus a low range, use
`find_byte2_or_below`. A threshold of 32 includes raw tabs and excludes
spaces. For a custom set, reuse a membership table with `find_byte_in`.
All four borrow the input and return the first matching byte offset.

Measure the distribution of distances to the first match. On a native
Ryzen AI Max+ 395 with Rust 1.103.0 nightly in release mode, the grouped
line scanner read 512 records of 8,192 bytes in a median 477 µs per batch.
The scalar scan took 2,150 µs. Short records and early hits do less work
per call. Measure them separately. See the [workloads and observed ranges](OPTIMIZATIONS.md#isotrip-line-framing)
for native and WebAssembly results.
