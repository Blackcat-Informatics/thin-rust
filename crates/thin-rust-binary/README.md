<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-binary

Read dependent binary fields from a slice or borrowed chunks. The caller
supplies an ordered declaration, an event buffer, a work allowance and a
stop signal. No heap, files, host services or external crates are required.

## Reading a counted sequence

```rust
use thin_rust_binary::{execute, Event, Field, Id, Kind, Operand, Order, Value};

let fields = [
    Field::once(0, Kind::Unsigned { bits: 8, order: Order::Big }),
    Field {
        count: Operand::Earlier(Id { field: 0, index: 0 }),
        ..Field::once(8, Kind::Unsigned { bits: 4, order: Order::Big })
    },
];
let mut buffer = [Event::default(); 3];
let values = execute(&[&[2, 0xab]], &fields, &mut buffer, 32, || false)?;
assert_eq!(values[2].start_bit, 12);
assert_eq!(values[2].value, Value::Unsigned(11));
# Ok::<(), thin_rust_binary::Error>(())
```

The [portable example](examples/thin-rust-binary-portable.rs) follows a
backward reference across chunk boundaries. It also checks rejection of
a truncated integer, an impossible displacement, a missing dependency
and a cancelled operation.

## Execution contract

Pass one slice as `&[bytes]` or a borrowed list of chunks. All chunks must
remain available throughout a call. Each occurrence has a stable identity
within its declaration, even if earlier fields are absent. A guard compares
the masked value of a previous integer with its expected value. A false
guard skips the field. A count of zero skips the position and width checks.
A referenced integer must exist in a completed earlier declaration.

An absolute position counts **bits** from the start of the concatenation.
For `Order::Big`, bit zero is the high bit of the first octet and carries
the most weight. For `Order::Little`, it is the low bit and carries the least.
Keep the order with the event when interpreting a partial octet.
Unsigned values occupy one through 64 bits. Exact byte sequences must
begin on a byte boundary. A region checks only its extent.

A relative position adds or subtracts a distance in **bytes** from an
absolute byte origin that may be at the end of the input. The target
byte offset must be divisible by the nonzero alignment. The alignment
applies to the start of the run. Repeated occurrences are adjacent.
The caller determines which fields may overlap and whether a target has
the required meaning. The reader checks the whole run before accessing it.

Return only the populated event prefix on success. Discard the buffer on
failure. Match the typed `Error` to distinguish a missing or nonnumeric
operand, invalid width, misalignment, overflow, truncation, mismatched
octets, exhausted storage, exhausted work and cancellation. Input sizes
and bit coordinates must fit in a 64-bit bit count. The only callback is
the caller's stop signal. Its panic propagates.

See [resource accounting](OPTIMIZATIONS.md) for costs. The crate uses
`core` on native Rust and WebAssembly. The code and examples are available
under `MIT OR Apache-2.0 OR MulanPSL-2.0`.
