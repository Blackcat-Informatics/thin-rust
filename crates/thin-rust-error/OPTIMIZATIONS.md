<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-error`

Inspection is a sequence of calls on a visitor. See the [README](README.md).
The crate allocates nothing during a visit, so its cost is the calls a
producer makes and the work a visitor does with them.

## Automatic

- A visit formats nothing and clones nothing. Every text, byte and nested
  value is a borrow of the original error.
- A nested cause or record is one borrowed value. The producer does not
  walk it, so an unread cause costs one call.
- `IoFailure` renders the message of a structured cause on the first call
  to `message` and never during inspection. Cloning it copies one pointer.

## Opt-in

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

An `ErrorVisitor` cannot skip or fail, and it receives every field unless
it overrides `is_stopped`. One that does override it sees no end for a
list or record open at the stop. `ControlledVisitor` adds one branch per
event and a `Result` per call. A producer that ignores `is_stopped` still
runs to its end after a stop, with every later event dropped, so its work
is bounded by its field count and not by the consumer. `IoFailure`
captures the message of an opaque I/O error once, when it is built, which
allocates outside inspection.
