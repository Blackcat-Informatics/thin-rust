<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Choosing a JSON reader

Read this before tuning JSON throughput, allocation costs or memory limits for large documents and JSON Lines.

| Input or goal | Start with | Storage decision |
| --- | --- | --- |
| Validation only | `validate_str` or `validate` | Check escapes without materializing decoded strings. |
| A few fields | `Reader::select_fields` | Borrow raw values and reuse a string for escaped keys. |
| One event at a time | `Reader::next_event_into` | Reuse one decode buffer. Use `read_batch` when events must coexist. |
| Arbitrary input chunks | `StreamReader` | Bound the largest encoded token separately from the whole document. |
| A single huge string | `FragmentReader` | Borrow text in parts and drain ordered output as it arrives. |
| JSON Lines | `JsonLines` | Bound each record. Split complete lines only when adding workers. |

For about 2 MiB of nested JSON Lines, four native workers validated
955 MB/s against 463 MB/s serially. With long strings the same calls
reached 11,269 and 12,321 MB/s respectively. Thread setup counts in
both parallel measurements. Measure the actual window size and record
mix before enabling the native `std` feature for scoped workers.

The [measurements and resource limits](OPTIMIZATIONS.md) give the test
inputs, compiler, host, spread and separate terabyte string check.
