<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-error

Borrowed inspection of structured errors. A producer reports a stable code
and its typed fields to a visitor. A consumer reads them without a rendered
message, a clone or an allocation. The error stays the owner of every value
the visitor receives.

The crate has no dependency and no unsafe code. It builds for
`wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-error = "0.1"
```

## Producing an error

Implement `StructuredError` with `error_visit!`. The macro matches every
variant and names every field in its pattern, so a new variant or field
fails to compile until the pattern lists it.

```rust
use thin_rust_error::StructuredError;

pub enum Refusal {
    TooLong { length: usize, limit: usize },
    Empty,
}

impl StructuredError for Refusal {
    thin_rust_error::error_visit! {
        TooLong { length, limit } => "too-long" {
            "length" => ByteCount(*length as u128),
            "limit" => ByteCount(*limit as u128),
        },
        Empty => "empty" {},
    }
}
```

A field is `"name" => Kind(value)` for a kind of `ErrorValue`,
`"name" => Absent`, `"name" => List(iterator)` or `"name" => Value(value)`
for a value built by an expression. For a struct, write
`@record self { every, field } => "code" { ... }`.

`error_sources!` implements `std::error::Error::source` from the variants
that hold a cause. The source is the original value: its address and type
are unchanged, and nothing is rendered.

`variant_from!` implements `From<Source>` for an error by wrapping the
source in one variant, which is the conversion `?` applies. The source
moves in once. The `as` form stores a rendering of the source and is the
only form that turns a cause into text.

## Consuming an error

| Interface | Receives | Use it when |
| --- | --- | --- |
| `ErrorVisitor` and `StructuredError::visit` | Every event | The consumer wants the whole error, as a renderer or a serializer does |
| `ControlledVisitor` and `inspect` | Events until it skips, stops or fails | The consumer looks for one field, bounds its work or can fail |

Each method of `ControlledVisitor` returns `Result<Flow, Failure>`.
`Flow::Skip` after `begin_list` or `begin_record` drops every event through
the matching end. `Flow::Stop` ends the visit, and `inspect` returns
`Inspection::Stopped`. An `Err` ends the visit, and `inspect` returns that
failure unchanged. A producer needs no change to support this: `inspect`
delivers no event after a stop even from a producer that keeps reporting.

A nested error or record arrives as a borrowed value, `ErrorValue::Cause`
or `ErrorValue::Record`. The consumer enters it by visiting it and skips it
by not doing so. A consumer that enters one with `inspect` returns
`Flow::Stop` when the nested visit reports `Inspection::Stopped`.

## Values

`ErrorValue` keeps kinds apart: absence, unsigned and signed integers,
Booleans, float bit patterns, characters, codes, text, messages,
identifiers, bytes, byte counts, causes and records. A code is a stable
machine identity chosen by the producer. An identifier is an opaque name
such as a path, a key or an IRI, which inspection neither parses nor
normalizes.

## Standard-library errors

The crate implements `StructuredError` for the standard parse, conversion,
UTF-8, time and I/O errors. `io_error` carries a structured cause through
`std::io::Error`, and `IoFailure` captures an I/O error once, shares it
without cloning and keeps its kind, OS code and original cause.
`io_error_kind_name` gives a portable name for each stable I/O category.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0`. The three complete license texts
accompany the crate.
