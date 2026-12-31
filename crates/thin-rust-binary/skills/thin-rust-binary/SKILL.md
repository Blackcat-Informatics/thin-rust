---
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: CC-BY-4.0
name: thin-rust-binary
description: Read dependent binary fields with original bit widths, earlier counts, conditional regions and checked relative offsets across borrowed chunks.
---

# Read a fixed-width field across chunks

Use `thin-rust-binary` without features when the caller retains the
whole input. The reader does no I/O. Pass one slice as `&[bytes]` or
a list of borrowed pieces. Use the returned prefix only on success.

```rust
use thin_rust_binary::{execute, Event, Field, Kind, Order, Value};

#[test]
fn split_integer_retains_its_width() {
    let fields = [Field::once(0, Kind::Unsigned { bits: 16, order: Order::Big })];
    let mut out = [Event::default()];
    let got = execute(&[&[0], &[7]], &fields, &mut out, 16, || false);
    let values = got.expect("two octets and enough work");
    assert_eq!(values[0].value, Value::Unsigned(7));
    assert_eq!(values[0].width_bits, 16);
}
```

Use `Id` to refer to a previous declaration and repetition. A missing
occurrence fails explicitly. Use bit offsets for absolute positions and
byte distances, origins and alignment for relative targets. Check the
target's meaning in the caller. Keep the event buffer and work allowance
separate. A cancelled operation never returns a successful prefix.

Put the example in `tests/binary_fields.rs` and run
`cargo test --locked --test binary_fields`. Also check the actual caller
with a short final chunk and a target outside the input.
