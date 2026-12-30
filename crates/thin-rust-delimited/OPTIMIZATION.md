<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-delimited

Read delimited records without allocating a string per field.

For plain lines use `lines` to skip field parsing. For CSV or TSV, set all
four ceilings in `Limits` before opening the reader. Send large fields to a
fallible sink in pieces when a whole field would exceed the buffer. Read
them in pieces with `FragmentReader`.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
