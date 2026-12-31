<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-arrow-ipc`

See the [README](README.md) for the types that the reader decodes and what it refuses.

## Resources

Two reservations when the schema is read: one record for each field and one for each
array of a batch. Batches reuse the second one, so no batch allocates. Every array,
text and name borrows from the input, which the caller holds in memory.

## Automatic

- The limits are checked before the step that they bound, and the count of fields is
  known before the first record is reserved.
- A UTF-8 column is checked as one text. Its values are then cut from it without
  another check. Only a column with other bytes below a null is checked value by value.
- Null counts are taken from the bitmap 64 slots at a time. A column without nulls
  drops its bitmap, and `is_valid` then reads nothing.

## Opt-in

- Refuse a stream by its schema before `next_batch`. No value has been read by then.
- Match `Array::values` once for each column, and iterate over the typed view inside
  the match.
- Ask `Array::all_valid` once and skip the test of each slot where it is true.
- Stop after any batch, or after any list of `Lists::iter`. Nothing more is read.

## Maximum throughput

No time has been measured for this crate, so none is stated.

## Minimum memory

Hold the stream once. Copy a value only where it must outlive the input. Write streams
as many small batches: the memory of the reader depends on the fields and not on the
rows.

## Trade-offs

- `next_batch` checks every column of the batch, also those that the caller ignores.
- The whole stream is one slice. Input in chunks has to be joined first.
- There are no vector kernels. The crate has no unsafe code.
