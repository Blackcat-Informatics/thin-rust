<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-arrow-ipc

A bounded reader of Arrow IPC streams, by the
[Arrow columnar format](https://arrow.apache.org/docs/format/Columnar.html) 1.5. It
gives the schema first, so a caller can refuse a stream by its columns before any
value is read. It then gives one record batch at a time as arrays that borrow from
the input.

The caller sets every limit. There are no defaults, so no read runs without a bound.
The dependencies are `thin-rust-allocation` and `thin-rust-error`. The crate needs
`alloc`, has no unsafe code and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-arrow-ipc = "0.1.0"
```

## Example

```rust
use thin_rust_arrow_ipc::{ArrowError, DataType, Ending, Limits, StreamReader, Values};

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

/// The names in the first column, or none where that column is not text.
fn names(stream: &[u8]) -> Result<Option<Vec<&str>>, ArrowError> {
    let mut reader = StreamReader::new(stream, LIMITS, Ending::Marker)?;
    // Only the schema has been read here.
    let first = reader.schema().fields().next();
    if first.map(|field| field.data_type()) != Some(DataType::Utf8) {
        return Ok(None);
    }
    let mut names = Vec::new();
    while let Some(batch) = reader.next_batch()? {
        let Some(column) = batch.columns().next() else {
            continue;
        };
        if let Values::Text(texts) = column.values() {
            let valid = (0..column.len()).filter(|&row| column.is_valid(row));
            names.extend(valid.filter_map(|row| texts.get(row)));
        }
    }
    Ok(Some(names))
}

assert_eq!(names(b"ARROW1\0\0"), Err(ArrowError::FileFormat));
```

The [portable example](examples/thin-rust-arrow-ipc-portable.rs) reads nested columns.

## What it reads

| Part | Accepted |
| --- | --- |
| Framing | Messages with the continuation indicator, metadata versions V4 and V5 |
| Schema | Every type of the format, dictionary encodings, field and schema metadata |
| Numbers | Integers of 8 to 64 bits, floating-point numbers of 16 to 64 bits, decimals of 32 to 256 bits |
| Dates and times | Dates, times, timestamps, durations and the three intervals |
| Bytes and text | `Binary`, `Utf8` and their large forms, `FixedSizeBinary` |
| Other values | `Null` and `Bool` |
| Nested | `List`, `LargeList`, `FixedSizeList`, `Struct` and `Map` |

`Values` gives the stored form, such as the unscaled integer of a decimal or the
count of a timestamp. `Field::data_type` states the scale, the unit and the time zone.
The two are apart, so the reader never rounds or converts.

`read_schema` reads a schema that is stored alone. A Parquet file can carry one in
its metadata, in Base64.

## What it refuses

- A batch with a view, a union, run-end encoding or a dictionary. The schema of the
  stream reports these, and the refusal comes with the first batch.
- Compressed batches, big-endian values and features that the reader does not know.
- The Arrow file format, and the framing without a continuation indicator that writers
  before Arrow 0.15.0 used.
- Every length, offset, count or text that is not valid. The refusal names the
  position in the input or the field.
- Bytes after the end-of-stream marker.

The format lets a stream end without a marker. A stream that was cut between two
messages is then a valid shorter stream. `Ending::Marker` requires the marker and refuses
every cut. `Ending::MarkerOrInputEnd` takes both.

## What stays with the caller

The reader reports whether a field is nullable and does not compare that with the
values. It does not check that a time is within a day, that a decimal has no more
digits than its precision, or that the keys of a map are unique or sorted. The value
of a null slot has no meaning, so ask `Array::is_valid` first.

## Limits

`Limits` bounds the input, the bytes of all buffers, reserved memory, nesting, fields,
rows, slots, text and work. A step beyond a limit is refused with `ArrowError::Limit`
before it is made. The totals count the whole stream. Nesting stops at `MAX_DEPTH`, 64
levels, whatever the caller allows.

A row count, slot count or byte count of a stream has to fit in the address space.
A 32-bit target refuses larger ones as an invalid length.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
