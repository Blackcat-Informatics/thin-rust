<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-frame

Length framing for hash preimages and wire encodings. Each field is written
behind its length, so two different lists of fields never give the same bytes.
The list `ab`, `c` and the list `a`, `bc` stay apart, whatever bytes the fields
hold.

The crate has no dependency and no unsafe code. It needs `core` only and builds
for `wasm32-unknown-unknown`. The default feature `std` adds the two functions
that append to a `Vec` and changes nothing else.

```toml
[dependencies]
thin-rust-frame = "0.1"
```

## Example

```rust
use thin_rust_frame::{Domain, frame_le, frame_le_with};

// The name of this family of preimages. It belongs to the format.
const RECORD: Domain = Domain::new(b"example/record/v1");

// Into a buffer.
let mut preimage = Vec::new();
for field in [RECORD.as_bytes(), b"ab", b"c"] {
    frame_le(&mut preimage, field);
}
assert_eq!(preimage[25..], *b"\x02\0\0\0\0\0\0\0ab\x01\0\0\0\0\0\0\0c");

// Straight into a digest or any other sink, without the buffer.
let mut sink = Vec::new();
for field in [RECORD.as_bytes(), b"ab", b"c"] {
    frame_le_with(field, &mut |part| sink.extend_from_slice(part));
}
assert_eq!(sink, preimage);
```

With a digest, the closure is `|part| digest.update(part)`.

## The bytes

| Frame | Bytes |
| --- | --- |
| Little-endian, for one field | The length in bytes as an unsigned integer of eight bytes, the least significant first. Then the field. |
| Labelled, for a label and a value | The length of the label in eight bytes, the most significant first. The label. The length of the value in the same form. The value. |

The field `ab` gives `02 00 00 00 00 00 00 00 61 62`. The label `k` with the
value `vv` gives `00 00 00 00 00 00 00 01 6b 00 00 00 00 00 00 00 02 76 76`.
There is no terminator, padding, count of fields or version, and the bytes are
the same on every target. They are frozen, because stored identities depend on
them.

The labelled frame exists for formats that already store it. Choose the
little-endian frame for a new one.

## Items

| Item | Contract |
| --- | --- |
| `frame_le(out, field)` | Appends the little-endian frame to a `Vec`. Needs the feature `std`. |
| `frame_le_with(field, sink)` | Hands the same bytes to a closure, in two parts. |
| `try_frame_le_with(field, sink)` | The same for a closure that can refuse a part. The first refusal ends the call. |
| `frame_le_display_with(length, value, sink)` | Frames the text of a `Display` value while it is rendered. Refuses a text of another length. |
| `prefix(length)` | The eight bytes of a length, for a field that another writer produces. |
| `frame_be_labelled(out, label, value)` | Appends the labelled frame to a `Vec`. Needs the feature `std`. |
| `frame_be_labelled_with(label, value, sink)` | Hands the same bytes to a closure, in four parts. |
| `frame_be_labelled_len(label, value)` | The length of the labelled frame, or `None` where it exceeds `usize`. |
| `Domain` | The text that names one family of preimages. |

## What the framing does not do

- It separates the fields of one list. For a list inside a list, frame the
  encoded inner list as one field, or write its number of fields before it.
- It does not tell two layouts apart. Start each preimage with a `Domain` of
  its own.
- It chooses no digest function and computes no digest. A digest of a framed
  list is as strong as the function that the caller takes.

## Cost

Eight bytes for each length. The sink forms copy no field and allocate nothing.
The `Vec` forms allocate at most once, and not where the buffer has room.
[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
