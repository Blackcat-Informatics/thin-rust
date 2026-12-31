<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-error

Borrowed inspection of structured errors. A producer reports a stable code
and its typed fields to a visitor. A consumer reads them without a rendered
message, a clone or an allocation. The error stays the owner of every value
the visitor receives.

The crate has no dependency and no unsafe code. It builds for
`wasm32-unknown-unknown`, and without its default feature for targets
that have `core` only.

```toml
[dependencies]
thin-rust-error = "0.1"
```

## The `std` feature

| Form | Dependency line | Holds |
| --- | --- | --- |
| Default | `thin-rust-error = "0.1"` | Everything below |
| `core` only | `thin-rust-error = { version = "0.1", default-features = false }` | The traits, `ErrorValue`, `visit_list`, `visit_record`, the four macros, `inspect`, `Diagnostic`, `render_into` and the implementations for the values of `core` |

The feature adds the implementations for `String`, `TryReserveError`,
`SystemTimeError`, `std::io::ErrorKind` and `std::io::Error`, and the items
`IoFailure`, `io_error` and `io_error_kind_name`. Only this crate can
implement its trait for a type of the standard library, so these cannot
live elsewhere. The feature changes no other item. A build with `alloc`
and no `std` does not get the implementations for `String` and
`TryReserveError`.

## Cost

- A structured visit and a call to `Display` are independent.
- `render_into` writes the longest complete UTF-8 prefix that fits in
  the supplied byte slice. Read `Diagnostic::truncated` to detect a short
  buffer. Visit `Diagnostic::error` for all fields. The writer allocates
  nothing. A producer can allocate while formatting.
- An error type gains no field. `Result<T, E>` is as wide as the caller's
  `E`.
- A visit allocates nothing. It makes one dynamic call for each event,
  and a producer written with `error_visit!` or `visit_list` makes one
  more, `is_stopped`, before each field and list entry. The indirection
  lets a cause nest as `&dyn StructuredError` and keeps one compiled
  `visit` for each error type.
- An `ErrorValue` is at most 32 bytes. An `IoFailure` is one pointer.

[OPTIMIZATIONS](OPTIMIZATIONS.md) names each allocation the `std` items
make.

## Example

A producer defines an error and reports its code and fields. A consumer
that wants one field stops at it.

```rust
use core::convert::Infallible;
use thin_rust_error::{
    ControlledVisitor, ErrorValue, Flow, Inspection, StructuredError, inspect,
};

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

/// Reads the limit of a refusal and nothing after it.
#[derive(Default)]
struct Limit(Option<u128>);

impl<'error> ControlledVisitor<'error> for Limit {
    type Failure = Infallible;

    fn variant(&mut self, code: &'static str) -> Result<Flow, Infallible> {
        // Another refusal has no limit to read.
        Ok(if code == "too-long" { Flow::Continue } else { Flow::Stop })
    }

    fn value(
        &mut self,
        name: Option<&'static str>,
        value: ErrorValue<'error>,
    ) -> Result<Flow, Infallible> {
        if let (Some("limit"), ErrorValue::ByteCount(limit)) = (name, value) {
            self.0 = Some(limit);
            return Ok(Flow::Stop);
        }
        Ok(Flow::Continue)
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) -> Result<Flow, Infallible> {
        Ok(Flow::Skip)
    }

    fn end_list(&mut self) -> Result<Flow, Infallible> {
        Ok(Flow::Continue)
    }

    fn begin_record(
        &mut self,
        _: Option<&'static str>,
        _: &'static str,
    ) -> Result<Flow, Infallible> {
        Ok(Flow::Skip)
    }

    fn end_record(&mut self) -> Result<Flow, Infallible> {
        Ok(Flow::Continue)
    }
}

let refusal = Refusal::TooLong { length: 9, limit: 8 };
let mut limit = Limit::default();
assert_eq!(inspect(&refusal, &mut limit), Ok(Inspection::Stopped));
assert_eq!(limit.0, Some(8));
```

## Producing an error

Implement `StructuredError` with `error_visit!`. The macro matches every
variant and names every field in its pattern, so a new variant or field
fails to compile until the pattern lists it.

A field is `"name" => Kind(value)` for a kind of `ErrorValue`,
`"name" => Absent`, `"name" => List(iterator)` or `"name" => Value(value)`
for a value built by an expression. For a struct, write
`@record self { every, field } => "code" { ... }`, and for a tuple struct
`@tuple self (every, field) => "code" { ... }`.

`error_sources!` implements `std::error::Error::source` from the variants
that hold a cause. The source is the original value: its address and type
are unchanged, and nothing is rendered.

`variant_from!` implements `From<Source>` for an error, which is the
conversion `?` applies. The source moves in once. It has three forms.

| Form | The variant stores |
| --- | --- |
| `Variant(Source)` | The source itself |
| `Variant(Source, ..) via function` | What `function` returns for the owned source, such as `Box::new` |
| `Variant(Source, ..) as function` | What `function` returns for a borrow of the source, such as `ToString::to_string` |

The first form keeps the cause and its type. The other two store whatever
the named function returns, so a function that renders the source turns
the cause into text. No form does that unless the function is named.

## Showing an error without all its fields

`core::error::Error` requires `Debug` of every error type.
`debug_non_exhaustive!` implements it for a type with a field that must not
be printed or has no `Debug`: the type name, the fields you list and `..`
for the rest.

```rust
struct Refused<'input, F> {
    name: &'input str,
    retry: F,
}

thin_rust_error::debug_non_exhaustive!(['input, F] Refused<'input, F> { name });

let refused = Refused { name: "frame", retry: || 9 };
assert_eq!(format!("{refused:?}"), r#"Refused { name: "frame", .. }"#);
assert_eq!((refused.retry)(), 9);
```

The brackets hold the parameters of the type with their bounds, and a type
without parameters has none. The list can be empty. An attribute before the
type goes to the generated `fmt`. The macro is new in version 0.1.1 and names
items of `core` alone.

## The error of a reader with a visitor

A reader that lends its input to a fallible visitor fails in two ways.
`VisitError<I, E>` holds the reader's own error in `Input` or the visitor's
error, unchanged, in `Visitor`. The reader implements `VisitMessages` for `I`
to state the two messages, and `?` converts an `I`. `source` returns the inner
error. The type is new in version 0.1.5.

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

Forward `is_stopped` and `is_skipping` when wrapping an `ErrorVisitor`.
After a skip, `visit_list` takes no entries and `visit_record` omits its
fields callback. Both send the end event to the adapter so that the next
sibling remains visible.

## Values

`ErrorValue` keeps kinds apart: absence, unsigned and signed integers,
Booleans, float bit patterns, characters, codes, text, messages,
identifiers, bytes, byte counts, causes and records. A code is a stable
machine identity chosen by the producer. An identifier is an opaque name
such as a path, a key or an IRI, which inspection neither parses nor
normalizes.

## Standard-library errors

The crate implements `StructuredError` for the standard parse, conversion,
UTF-8, time and I/O errors. The rows for a `std` path and for `String`
need the `std` feature. `io_error` carries a structured cause through
`std::io::Error`, and `IoFailure` captures an I/O error once, shares it
without cloning and keeps its kind, OS code and original cause.
`io_error_kind_name` gives a portable name for each stable I/O category.

The codes and fields the crate reports are part of its interface.

| Value | Code | Fields |
| --- | --- | --- |
| `core::fmt::Error` | `std-format` | None |
| `std::collections::TryReserveError` | `std-try-reserve` | None |
| `core::num::TryFromIntError` | `integer-conversion-range` | None |
| `core::num::ParseIntError` | `std-integer-parse` | `kind`, a cause |
| `core::num::IntErrorKind` | `std-integer-kind` | `name`, a code or absent; `native_discriminant`, unsigned |
| `core::num::ParseFloatError` | `std-float-parse` | None |
| `core::str::ParseBoolError` | `std-bool-parse` | None |
| `core::str::Utf8Error` | `std-utf8` | `valid_up_to`, a byte count; `error_len`, a byte count or absent |
| `std::time::SystemTimeError` | `std-system-time` | `seconds` and `nanoseconds`, unsigned |
| `std::io::ErrorKind` | `std-io-kind` | `name`, a code or absent; `native_discriminant`, unsigned |
| `std::io::Error` and `IoFailure` | `std-io` | `kind`, a record; `raw_os_error`, signed or absent; `message`, a message or absent; `cause`, a cause or absent |
| The carrier made by `io_error` | `std-io-native-cause` | `cause`, a cause |
| `()` | `unit` | None |
| `u32` and `usize` | `unsigned-evidence` | `value`, unsigned |
| `str` and `String` | `text-value` | `text` |
| A pair of two values | `pair` | `first` and `second`, records |

`std::io::Error` reports `kind` as record events and `message` as absent.
`IoFailure` reports `kind` as a borrowed record and `message` as the
captured text of an opaque error.

A `native_discriminant` is the compiler's own number for the category. It
identifies a category within one build and is not a stable code.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0`. The three complete license texts
accompany the crate.
