<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-arrow-ipc`

See the [README](README.md) for the types that the crate reads and writes and what it refuses.

## Resources

The reader reserves one record for each field and one for each array of a batch, both when
it reads the schema, and no batch allocates. Every array, text and name borrows from the
input, which the caller holds in memory. The writer reserves one record for each field and
puts values straight from iterators into the output, which grows by a quarter at a time.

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
- Reserve the vector for the writer when the size of the stream is roughly known. It
  then does not grow.
- Declare a field without nulls with `FieldSpec::required`. The writer then leaves out
  its validity bitmap, which it writes for every other field.
- Stop after any batch, or after any list of `Lists::iter`. Nothing more is read.

## Maximum throughput

No time has been measured for this crate, so none is stated.

## Minimum memory

Hold the stream once. Copy a value only where it must outlive the input. The memory of
the reader depends on the fields and not on the rows. When writing, send the bytes away
after each batch and clear the vector: it then holds only the largest batch.

## Trade-offs

- `next_batch` checks every column of the batch, also those that the caller ignores.
- The writer runs through a nested column once for each level: the lengths of the lists,
  then their elements.
- The input of the reader is one slice. Input in chunks has to be joined first.
- There are no vector kernels. The crate has no unsafe code.
