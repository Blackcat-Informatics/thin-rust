<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-cbor

Read CBOR, as [RFC 8949](https://www.rfc-editor.org/rfc/rfc8949) defines it,
as a sequence of events with byte ranges, and write events as deterministic CBOR
or as they were read. The crate has no value tree: the caller builds its own values. It
depends on `thin-rust-error` alone, uses `core` and `alloc` and builds for
`wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-cbor = "0.1.0"
```

## Example

```rust
use thin_rust_cbor::{Event, Kind, Limits, Mode, Policy, Reader, Writer};

let limits = Limits { input: 1024, output: 1024, depth: 8, string: 256, events: 100 };
let mut out = Vec::new();
let mut writer = Writer::new(&mut out, limits);
writer.event(Event::BeginMap(Some(2)))?;
writer.event(Event::Text("id"))?;
writer.event(Event::Unsigned(500))?;
writer.event(Event::Text("ratio"))?;
writer.event(Event::Float(1.5.into()))?;
writer.finish()?;
assert_eq!(out, b"\xa2\x62id\x19\x01\xf4\x65ratio\xf9\x3e\x00");

let policy = Policy { mode: Mode::Deterministic, tags: &[] };
let mut reader = Reader::new(&out, policy, limits)?;
let mut numbers = Vec::new();
while let Some(token) = reader.next_event()? {
    if let Event::Unsigned(value) = token.event {
        numbers.push((value, token.start..token.end));
    }
}
assert_eq!(numbers, [(500, 4..7)]);

let error = Reader::new(b"\x18\x05", policy, limits)?.finish().unwrap_err();
assert_eq!((error.kind, error.offset), (Kind::Head, 0));
# Ok::<(), thin_rust_cbor::Error>(())
```

## Read

`Reader` takes one data item that fills its input. Read until `next_event`
returns `None`, or call `finish`: only then is the item complete with nothing
after it. An event borrows from the reader until the next call. The byte ranges
of the events join without a gap, so that they give the whole input.

| Event | Token |
| --- | --- |
| `Unsigned`, `Negative` | An integer. `Negative(n)` is the value -1 - n. |
| `Bignum` | Tag 2 or 3 with its byte string |
| `Bytes`, `Text` | A whole string. Chunks are joined. Text is checked as UTF-8, each chunk by itself. |
| `Float` | The exact bits in one of three widths. `to_f64` gives the value. |
| `Bool`, `Null`, `Undefined`, `Simple` | A simple value |
| `Tag` | A tag number that the policy admits. The tagged item follows. |
| `BeginArray`, `BeginMap` | A container with its number of items or pairs, or `None` for an indefinite length |
| `End` | The end of a container of indefinite length. A container of a stated length has no such event. |

`Policy::mode` selects the accepted encodings.

- `Mode::Lax` accepts indefinite lengths, heads and floats longer than
  necessary, bignums that fit an ordinary integer, and map keys in any order.
  It passes on repeated keys: a caller that needs unique keys checks them.
- `Mode::Deterministic` accepts the encoding of RFC 8949, section 4.2.1, alone.

Both modes refuse an item that is not well-formed, text that is not UTF-8, and
each tag number that `Policy::tags` does not list. Tag 2 or 3 over a byte string
is a bignum. Over another item, deterministic mode refuses the tag, and lax mode
reads it as `Tag` when the policy lists its number. The content of an admitted tag
is not checked.

## Write

`Writer::new` appends one deterministic item to a `Vec<u8>`. It chooses the shortest
head and float, and writes a bignum as an ordinary integer if it fits one. The
caller states each length and sends map keys in ascending order of their encoded
bytes. The writer refuses an indefinite length and a key that is out of order or
repeated. After a refusal the output is as it was before the document. Call
`finish`, because a writer that is dropped earlier leaves an incomplete item.

`Writer::preserving` writes the events of a lax read as they are given: a
bignum keeps its digits, a float its width, a container of indefinite length its
break, a map its key order, and tag 2 or 3 over another item stays a tag. The
output reads back under `Mode::Lax` as the same events. The bytes can differ
from the input: a head becomes the shortest one, and a chunked string becomes a
string of definite length. `Mode::Deterministic` accepts the output only if the
events are already deterministic. Use this writer to copy a lax document without
changing its events.

## Limits and errors

The caller sets every field of `Limits`. There is no default. Each limit is
inclusive.

| Limit | Counts | Refusal |
| --- | --- | --- |
| `input` | Bytes given to a reader | `Kind::Input` |
| `output` | Bytes appended by a writer | `Kind::Output` |
| `depth` | Arrays and maps open together, empty ones included. A tag opens nothing. | `Kind::Depth` |
| `string` | Content bytes of one string or bignum, over all its chunks | `Kind::String` |
| `events` | Events of one document | `Kind::Events` |

The length in `BeginArray` and `BeginMap` is a claim of the input. Do not reserve
storage from it without a bound. Open containers are held on the heap, so that
deep input cannot exhaust the call stack.

An `Error` has a `kind` and the byte `offset` of the fault, and every later call
returns the same error. Its structured code starts with `cbor-` and ends with the
name of the kind in lower case, such as `cbor-key-order`. Its one field is
`offset`, a byte count.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples in
its documents. The three complete license texts accompany the crate.
