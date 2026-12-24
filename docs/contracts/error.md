<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Borrowed error inspection

`thin-rust-error` lets a caller inspect a failure without constructing a
message or owning a second copy of its fields. It is a dependency-free
library. A command, a decoder and a host that never prints an error
can all use the same contract.

## Clean-room inputs

Use this contract and the [project plan](../../PLAN.md#first-delivery--structured-errors-and-command-line-parsing).
The external reference is the public
[Rust 1.98 Error contract](https://doc.rust-lang.org/1.98.0/core/error/trait.Error.html),
in particular the lifetime and meaning of `source`. Use the API description
only. Exclude example bodies, source links and implementations. The Rust
documentation is available under MIT or Apache-2.0. No text, tests or
data from it ship in a crate.

Apply the [separation procedure](../../PLAN.md#separate-specification-from-implementation).
Record the exact references used, independent authorship and rights review
in the [contribution inventory](../../PROVENANCE.md#library-contributions).
Keep consumer comparisons on the verification side. The examples below
are original acceptance cases. The codes belong to the example producer.

## Observable contract

- An error identifies its variant with a stable, nonempty code chosen by
  the producing library. The code is independent of language, formatting,
  numeric enum layout and the host. Document its meaning and field schema.
- A visitor can read the code, visit named fields in declaration order
  and inspect the original cause separately. Each field occurs once per
  record. Distinguish absence from an empty value. Preserve booleans,
  signed and unsigned integers, borrowed text and opaque bytes as distinct
  values. Preserve list order and record boundaries at every level.
- The caller can skip a nested value or stop inspection. Stopping prevents
  subsequent visits, including the cause. A failure from the visitor
  returns to the caller unchanged. Inspection leaves the original error
  usable. Borrowed values can never outlive the data they reference.
- Inspection neither renders a diagnostic nor allocates, clones, performs
  I/O or panics on valid inputs. Visiting a record takes work proportional
  to the fields visited. Leave traversal of a cause chain to the caller.
- A conversion macro evaluates its input once. Conversion preserves the
  source and its type when the destination has a cause. No conversion
  implicitly flattens the cause into text. The public interface and the
  macro work in a crate with no parser, lexer or hash dependency.

## Acceptance cases

Use a consumer-defined error with code `frame.short`. Give it three fields
in order, `offset` as unsigned 9, `prefix` as bytes `00 ff` and `parts` as a
list of two records. In the first record `label` is the empty string and
`delta` is signed −1. In the second, `label` is absent and `delta` is signed
zero. Attach one distinct cause whose display operation fails if called.

| Observation | Required result |
| --- | --- |
| Visit everything | Recover the exact code, types, values, order and record boundaries. Borrow the original prefix buffer and identify the original cause. Never invoke display. |
| Skip `parts` | Observe the two earlier fields and the cause without entering either list element. |
| Stop at `prefix` | Visit no later field or cause. A new visit still sees the complete error. |
| Return a visitor failure on the first record | Return the same failure without entering the second record. |
| Convert a cause produced by a counted expression | Evaluate it once and preserve access to the original cause through the standard error interface. |
| Visit an error with no fields or cause | Return its code, an empty field sequence and no cause. |

Run a complete visit and an early stop on native hosts and WebAssembly.
Measure allocation calls separately with a nonallocating visitor. Exercise
the public interface from `thin-rust-args` and a standalone caller.
