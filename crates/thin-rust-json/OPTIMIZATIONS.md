<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# JSON events and formatted output

## Resources

Borrow plain strings and numbers. Bound each encoded input, output,
container depth and scratch storage. Use a caller string for output.

## Automatic

The reader and writer each keep a stack proportional to nesting depth.
They walk containers iteratively. Unescaped keys, string values and
numbers borrow the source. The reader allocates for escaped text alone
besides the stack. Ordered output writes each event as it arrives.

## Opt-in

Sorting holds decoded keys and member ranges for open objects.
Reordering an object copies its formatted contents through one reusable
string. An object already in order needs no such copy. Redaction still
checks every value. Exact mode validates once before copying the input.

## Maximum throughput

Use `format_into` with the same destination. Clear it between documents.
Emit events directly for typed data. Reserve `first_difference` for a
mismatch. Run `make bench CRATE=thin-rust-json` to measure the cost of each
representation on the same small document.

## Minimum memory

Use `Reader` alone to validate or inspect input. Drop each event before
reading the next. `Limits::work` bounds each escape buffer and separately
the sum of live sorting records, owned keys and reorder text. It counts
used bytes and excludes spare capacity. Comparison can retain both
formatted documents and a path of decoded keys or array indices.

## Trade-offs

Ordered output retains differences in key order and duplicates. Sorting
makes order irrelevant at the cost of additional storage and comparisons.
Neither pretty mode preserves the original escape spelling or whitespace.
Choose exact mode for those distinctions.
