<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Borrowed error inspection

`thin-rust-error` lets a caller inspect a failure without constructing a
message or owning a second copy of its fields. It is a dependency-free
library. A command, a decoder and a host that never prints an error
can all use the same contract.

## Origin and references

`thin-rust-error` moves the error inspection module and the `Debug` macro of
`purrdf-hash` and the conversion macro of `purrdf-lex` under
the [move procedure](../../PLAN.md#move-code-with-a-verified-origin). Record
the donor revision, paths and origin review in the
[contribution inventory](../../PROVENANCE.md#library-contributions).
The external reference is the public
[Rust 1.101.0 Error contract](https://doc.rust-lang.org/1.101.0/core/error/trait.Error.html),
in particular the lifetime and meaning of `source`. No text, tests or data
from the Rust documentation ship in the crate. The examples below are
original acceptance cases. The codes belong to the example producer.

## Interface

A producer implements `StructuredError`, by hand or with `error_visit!`,
and reports to an `ErrorVisitor`: one code, then each field as a value, a
list or a record. `ErrorValue` is the closed set of value kinds. A nested
error or record is a borrowed value, `ErrorValue::Cause` or
`ErrorValue::Record`, which the consumer enters by visiting it.
`error_sources!` implements the standard `source` from the variants that
hold a cause. `variant_from!` implements `From` for an error by wrapping a
source in one variant. `debug_non_exhaustive!` implements `Debug` for a type
from the fields that the caller lists.

A consumer that reads everything implements `ErrorVisitor`. A consumer
that skips, stops or fails implements `ControlledVisitor` and calls
`inspect`. Each of its methods returns a `Flow` or the visitor's own
failure. A producer serves both without change.

## Observable contract

- An error identifies its variant with a stable, nonempty code chosen by
  the producing library. The code is independent of language, formatting,
  numeric enum layout and the host. Document its meaning and field schema.
- A visitor reads the code and then the named fields in declaration
  order. Each field occurs once per record. A cause is a field of its
  error and is also the standard source. Distinguish absence from an empty
  value. Preserve booleans, signed and unsigned integers, borrowed text
  and opaque bytes as distinct values. Preserve list order and record
  boundaries at every level.
- Under `inspect`, the visitor can skip a list or a record and can stop.
  It skips a borrowed cause or record by not visiting it. Stopping
  prevents every later event, including the cause, from any producer. A
  producer may return early once `ErrorVisitor::is_stopped` is true.
  When `ErrorVisitor::is_skipping` is true, the producer may omit the
  contents but still sends the matching end unless stopped. The default
  answer is false. The adapter filters eager producers as well. A
  failure from the visitor returns to the caller unchanged. Inspection
  leaves the original error usable. Borrowed values can never outlive the
  data they reference.
- Inspection neither renders a diagnostic nor allocates, clones, performs
  I/O or panics on valid inputs. Visiting a record takes work proportional
  to the fields visited. Leave traversal of a cause chain to the caller.
- The crate links `core` only. Its default feature `std` adds the
  implementations for standard-library types and the I/O items, and
  changes no other item. Build the library without the feature for a
  target that has no standard library, and run the tests in both forms.
- A conversion macro evaluates its input once. Conversion preserves the
  source and its type when the destination has a cause. No conversion
  implicitly flattens the cause into text.
- `debug_non_exhaustive!` shows the type name, the listed fields in the
  order of the list and then the marker of the standard library for fields
  left out. An empty list shows the name and the marker. The macro takes a
  type with lifetimes, type arguments and bounds, and passes attributes to
  the generated `fmt`. It needs `Debug` of the listed fields alone and
  expands to items of `core`.
- A declared source is the original cause: the same address and type,
  with no conversion to text. Capturing an I/O error in `IoFailure` keeps
  the original error and its cause. The public interface and the macros
  work in a crate with no parser, lexer or hash dependency.

## Acceptance cases

Use a consumer-defined error with code `frame.short`. Give it four fields
in order: `offset` as unsigned 9, `prefix` as bytes `00 ff`, `parts` as a
list of two records and `cause` as one distinct cause whose display
operation fails if called. In the first record `label` is the empty string
and `delta` is signed −1. In the second, `label` is absent and `delta` is
signed zero.

| Observation | Required result |
| --- | --- |
| Visit everything | Recover the exact code, types, values, order and record boundaries. Borrow the original prefix buffer and identify the original cause. Never invoke display. |
| Skip `parts` | Observe the two earlier fields and the cause without entering either list element. |
| Stop at `prefix` | Visit no later field or cause. A new visit still sees the complete error. |
| Return a visitor failure on the first record | Return the same failure without entering the second record. |
| Convert a cause produced by a counted expression | Evaluate it once and preserve access to the original cause through the standard error interface. |
| Show a type through `debug_non_exhaustive!`: a plain one, one with a lifetime, one with type arguments and one with no listed field | Print the name, the listed fields and the marker. Never ask a field that is not listed for its `Debug`. |
| Ask an error for its declared source | Return the original cause at its address with its type, without rendering it. |
| Visit an error with no fields or cause | Return its code, an empty field sequence and no cause. |
| Stop or skip under a producer that never asks whether the visit stopped | Deliver no event after the stop, and none inside the skipped value. |

Run a complete visit and an early stop on native hosts and WebAssembly.
Measure allocation calls separately with a nonallocating visitor. Exercise
the public interface from `thin-rust-args` and a standalone caller.
