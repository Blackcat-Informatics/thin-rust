<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-parquet

A bounded reader and writer of Parquet files, by the
[Parquet format](https://github.com/apache/parquet-format) 2.10.0. The reader takes the
footer first, so a caller can refuse a file by its schema before any page is read. It then
gives one column of one row group at a time as a stream of values, nulls and ends of lists.
The writer takes the same stream, and appends one row group at a time to a vector of the
caller.

The caller sets every limit. There are no defaults, so no read or write runs without a bound. The
dependencies are `thin-rust-allocation`, `thin-rust-base64` and `thin-rust-error`. The
crate needs `alloc`, has no unsafe code and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-parquet = "0.1.0"
```

## Example

```rust
use thin_rust_parquet::{DataType, Event, Limits, Logical, ParquetError, ParquetFile};

const LIMITS: Limits = Limits {
    input_bytes: 64 << 20,
    decoded_bytes: 64 << 20,
    memory_bytes: 1 << 20,
    depth: 8,
    fields: 1_000,
    rows: 1_000_000,
    cells: 100_000_000,
    text_bytes: 32 << 20,
    work: 1_000_000_000,
};

/// The values of the first column, or none where that column is not text.
fn names(file: &[u8]) -> Result<Option<Vec<&str>>, ParquetError> {
    let mut file = ParquetFile::open(file, LIMITS)?;
    // Only the footer has been read here.
    let first = file.schema().next().map(|field| field.data_type());
    let Some(DataType::Primitive { column, logical: Some(Logical::String), .. }) = first else {
        return Ok(None);
    };
    let mut names = Vec::new();
    for group in 0..file.row_groups() {
        for event in file.column(group, column)? {
            if let Event::Text(name) = event? {
                names.push(name);
            }
        }
    }
    Ok(Some(names))
}

assert_eq!(names(b"ARROW1\0\0"), Err(ParquetError::NotParquet { offset: 0 }));
```

The [portable example](examples/thin-rust-parquet-portable.rs) reads nested columns and
writes them to a new file.

## What it reads

| Part | Accepted |
| --- | --- |
| Pages | Data pages of versions 1 and 2, not compressed |
| Values | `PLAIN`, and booleans also in `RLE` runs |
| Levels | `RLE` |
| Storage | All eight physical types, with `INT96` as 12 bytes |
| Meanings | The logical types of the format, and the older converted types |
| Nested | Lists in every shape that the format names, maps, groups and repeated fields |

`DataType::Primitive` states how a column is stored and what its values mean. The values
are given as stored, such as the unscaled integer of a decimal, so the reader never
rounds or converts. Text of the `STRING`, `ENUM` and `JSON` types is checked as UTF-8
and given as text.

`ParquetFile::arrow_schema` decodes the Arrow schema that a writer can store in the
metadata. The crate does not read that schema. `thin-rust-arrow-ipc` does.

## Values, nulls and lists

Each row of a column is one value, one null or one list from its `Event::Open` to its
`Event::Close`. A map is a list, whose key column and value column each give one part for
an entry. `Event::Null` states which field on the path to the column is absent: 0 for a
field of the schema, and one more for each list, map and group below it. A group that is
absent and a value that is absent within a group are thereby told apart.

## What it refuses

- Columns that state a compression codec, even where a page of version 2 in them is not
  compressed. They are refused before any of their pages is read.
- Dictionary pages, index pages and every encoding but those above. Some writers,
  polars among them, use a dictionary unless told otherwise, and their files are then
  refused.
- Encrypted footers and columns, and column chunks in other files.
- A physical type, logical type or time unit that the format 2.10.0 does not name.
- A value in a column of the `UNKNOWN` type, which is always null.
- A column chunk without its metadata.
- Every length, offset, count, level or text that the reader uses and that is not valid.

## What it does not check

Page checksums, statistics, page indexes, Bloom filters, sorting columns, field
identifiers, sizes of row groups and the key-value metadata of a column chunk are not read. Nor are
the encodings, the path, the uncompressed size and the `file_offset` that a column chunk
states, even where they are wrong or missing. The chunks of a row group belong to the
columns by their order. A chunk starts at the least of the page offsets that it states. The encoding that a header names for the levels of a column that has
none of that kind is ignored, as parquet-mr writes `BIT_PACKED` for them.

Where an element has both a logical type and an older converted type, the logical type
counts. A page is read by the header that belongs to its kind, and a second one is ignored.
A page of version 2 can hold more nulls than it states, because pyarrow leaves some null and
empty lists out of that count. It cannot hold fewer.

## What it writes

`ParquetWriter::new` starts a file with the columns of a list of `FieldSpec`,
`ParquetWriter::row_group` writes one row group and `ParquetWriter::finish` writes the
footer. Each column is given as the parts that `ParquetFile::column` gives.

```rust
use thin_rust_parquet::{
    Event, FieldSpec, Logical, ParquetError, ParquetWriter, Physical, TypeSpec, WriteLimits,
};

const LIMITS: WriteLimits = WriteLimits {
    output_bytes: 64 << 20,
    memory_bytes: 16 << 20,
    depth: 8,
    fields: 1_000,
    rows: 1_000_000,
    cells: 100_000_000,
    text_bytes: 32 << 20,
    work: 1_000_000_000,
};

/// A file with one row group of two columns: a number and a list of texts.
fn table(rows: &[(i64, Vec<&str>)]) -> Result<Vec<u8>, ParquetError> {
    let word = FieldSpec::new("element", Physical::ByteArray, Some(Logical::String)).required();
    let fields = [
        FieldSpec::new("id", Physical::Int64, None).required(),
        FieldSpec::nested("words", TypeSpec::List(&word)),
    ];
    let mut file = Vec::new();
    let mut writer = ParquetWriter::new(&fields, &[("source", Some("list"))], LIMITS, &mut file)?;
    writer.row_group(&mut file, rows.len(), |group| {
        group.column(rows.iter().map(|(id, _)| Event::Int64(*id)))?;
        group.column(rows.iter().flat_map(|(_, words)| {
            let words = words.iter().map(|word| Event::Text(word));
            [Event::Open].into_iter().chain(words).chain([Event::Close])
        }))
    })?;
    writer.finish(&mut file)?;
    Ok(file)
}

assert!(table(&[(1, vec!["a", "b"]), (2, vec![])]).is_ok());
```

Each column chunk is one data page of version 1 with `PLAIN` values, not compressed. Lists
and maps have the three levels that the format names. A logical type is written with its
older converted type where the format has one. The file holds no statistics, no page index
and no name of the program that wrote it. The same schema, metadata and values give the
same bytes.

These are refused, and the vector of the caller is then as it was before the call:

- A schema without a field, a group without a field, a map whose key can be null and a
  logical type that its storage does not allow.
- The item of a list under another name than `element`, and the key or the value of a map
  under another name than `key` or `value`. The format fixes these names.
- A value of another type or width, a null where the field has none and a list that
  is not ended.
- A column with other rows than its row group, and a row group without all its columns.
- Columns of one list or group that state other lengths or nulls of it.
- A page of more than 2 147 483 647 bytes or slots, which the format cannot state. Write
  such a column as more row groups.

A refused row group does not end the file. The writer gives back the memory of its columns
and can go on with another one, such as a smaller one after a refusal of the memory limit.
The writer does not check that the names of the fields of one group are different, and some
readers refuse a file where they are not.

## What stays with the caller

Neither the reader nor the writer checks that a time is within a day, that a decimal has no more digits
than its precision, that an integer fits its stated width or that the keys of a map are
unique.

## Limits

`Limits` bounds the input, the bytes decoded out of it, reserved memory, nesting, fields,
rows, slots, text and work. `WriteLimits` bounds the output in place of the first two. A step beyond a limit is refused with `ParquetError::Limit`
before it is made. The totals count everything that one `ParquetFile` reads, so a column
that is read twice counts twice. Those of a writer count the whole file, without the row
groups that were refused. Nesting stops at `MAX_DEPTH`, 64 levels, whatever the
caller allows.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
