<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-parquet`

See the [README](README.md) for the files that the crate reads and writes and what it
refuses.

## Resources

Opening a file reserves the records of the schema, the row groups, the column chunks and
the metadata. Reading a column reserves nothing: levels and values are decoded from the
input as they are taken, and every name, byte string and text borrows from it. The input
is one slice, which the caller holds in memory. Writing holds the levels and values of one
column at a time.

## Automatic

- The count of each list of the footer is checked against the bytes that are left before
  any record is reserved.
- A column without lists or nulls reads no levels.
- A column is read without regard to the others, so an unread column costs nothing after
  the footer.
- A column that is a field of the schema itself is read and written without the steps
  that lists and groups need.
- A run of eight equal levels or more is written as one run, so a column without nulls
  states them in a few bytes.

## Opt-in

- Refuse a file by its schema before `column`. No page has been read by then.
- Take only the columns that are needed.
- Stop after any part. Nothing more is decoded.
- Mark a field that is never null as `required`. Its definition level is then not written.
- Give the writer a vector with room for the file. It then does not grow.
- Take the bytes out of the vector after each row group. The writer counts its own
  position, so the vector holds no more than one row group.

## Maximum throughput

Make a column a field of the schema itself where the data allows it, and take its parts in
one loop. Mark it `required` where it has no nulls: no level is then read or written.
No time is stated here, because it depends on the machine and the data.

## Minimum memory

Hold the file once. Copy a value only where it must outlive the input. The memory of the
reader depends on the fields and row groups and not on the rows.

The memory of the writer depends on the longest column of a row group, so smaller row
groups hold less. For the column that it writes it holds the values in their stored form,
four bytes for each slot and the coded levels. It also holds the slots of the column
before, to compare the lists and groups that both are in. These buffers are kept from one
column to the next within `WriteLimits::memory_bytes`, and given back after the row group.
A buffer that grows counts twice while its contents move, once with its old size and once
with its new one, so give the limit room for that.

## Trade-offs

- Each call of the iterator gives one part, so a long column of one type pays for the
  choice of its type at every value.
- The input of the reader is one slice. Input in ranges has to be joined first.
- Each column chunk of the writer is one page. A reader that skips pages has nothing to skip
  within a row group.
- The writer uses no dictionary and no compression, so repeated values take their full size.
- There are no vector kernels. The crate has no unsafe code.
