<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-error`

Inspection is a sequence of calls on a visitor. See the [README](README.md).
The crate allocates nothing during a visit, so its cost is the calls a
producer makes and the work a visitor does with them.

## Resources

Visit borrowed fields without copying. Use `render_into` for a bounded UTF-8
message that retains the error for inspection even after truncation.

## Automatic

- A visit formats nothing and clones nothing. Every text, byte and nested
  value is a borrow of the original error.
- A nested cause or record is one borrowed value. The producer does not
  walk it, so an unread cause costs one call.
- `IoFailure` renders the message of a structured cause on the first call
  to `message` and never during inspection. Cloning it copies one pointer.
- Making an error, converting it with `variant_from!`, reading its source
  and visiting it allocate nothing.

## Allocations

Only the `std` items allocate, and each allocation has one reason.

| Call | Allocations | Reason |
| --- | --- | --- |
| `io_error` | 3, or 2 for a cause of size zero | One box holds the cause behind its erased type, so that one concrete type finds it again. `std::io::Error::new` makes the other two for any custom payload. |
| `IoFailure::from` of a structured cause | 1 | The payload that every clone shares. |
| `IoFailure::from` of an opaque error | 1, and what rendering the message allocates: one more for a fixed text | The payload and the message text. An opaque error has no fields, so its message is kept once. |
| First `IoFailure::message` on a structured cause | The rendered text | Presentation is rendered on request and kept. |
| A conversion named in `variant_from!` with `as` or `via` | What the named function allocates | The caller chose it. |

## Opt-in

Use `visit_list` for an exact-size iterator and `visit_record` for a
temporary view. Both test `is_skipping` after the opening event and
balance a skipped field before continuing.

- `inspect` with a `ControlledVisitor` ends a visit at `Flow::Stop` and
  drops a list or record at `Flow::Skip`.
- A hand-written `visit` may test `ErrorVisitor::is_stopped` before an
  expensive field. `error_visit!` and `visit_list` test it before each
  field and each list entry.

## Maximum throughput

Stop as soon as the answer is known. A producer written with
`error_visit!` returns at the next field. Read the code first and enter a
cause only when the code calls for it. Keep visitor state in fixed fields
and borrow payloads for the lifetime of the error.

## Minimum memory

Store borrows, not copies: a visitor with the `'error` lifetime keeps
`&'error str` and `&'error [u8]` from the events it receives. Keep an
`IoFailure` where an I/O error must be shared, since its clones share one
payload.

## Trade-offs

A producer can ask `is_skipping` once at a compound field. The call
saves one draw per skipped list entry or the entire record callback.
In a list of 128 entries followed by a scalar, `visit_list` draws zero
entries on a skip and still supplies the scalar. An eager producer can
compute all 128 entries. The adapter filters its events in either case.
A stop permits the producer to return without balancing its open fields.
`IoFailure` captures opaque text when built, outside inspection.
