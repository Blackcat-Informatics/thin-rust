<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-parquet`

See the [README](README.md) for the files that the crate reads and what it refuses.

## Resources

Opening a file reserves the records of the schema, the row groups, the column chunks and
the metadata. Reading a column reserves nothing: levels and values are decoded from the
input as they are taken, and every name, byte string and text borrows from it. The input
is one slice, which the caller holds in memory.

## Automatic

- The count of each list of the footer is checked against the bytes that are left before
  any record is reserved.
- A column without lists or nulls reads no levels.
- A column is read without regard to the others, so an unread column costs nothing after
  the footer.

## Opt-in

- Refuse a file by its schema before `column`. No page has been read by then.
- Take only the columns that are needed.
- Stop after any part. Nothing more is decoded.

## Maximum throughput

No time has been measured for this crate, so none is stated.

## Minimum memory

Hold the file once. Copy a value only where it must outlive the input. The memory of the
reader depends on the fields and row groups and not on the rows.

## Trade-offs

- Each call of the iterator gives one part, so a long column of one type pays for the
  choice of its type at every value.
- The input of the reader is one slice. Input in ranges has to be joined first.
- There are no vector kernels. The crate has no unsafe code.
