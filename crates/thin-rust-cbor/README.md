<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-cbor

Read and write CBOR as [RFC 8949](https://www.rfc-editor.org/rfc/rfc8949)
defines it, one data item as a sequence of events. Strings borrow from the
input. A refusal names its cause and a byte offset.

The wire engine lives in `thin-rust-cbor-core`. This adapter needs `alloc` and no
standard library, holds no unsafe code and builds for
`wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-cbor = "0.1.0"
```

## Example

```rust
use thin_rust_cbor::{Error, Event, Kind, Options, Profile, Reader, encode, validate};

// A map of indefinite length with its keys out of order.
let input = b"\xbf\x61b\x18\x01\x61a\x81\x02\xff";
let mut reader = Reader::new(input, Options::default())?;
let mut events = Vec::new();
while let Some(event) = reader.next_event()? {
    events.push(event);
}
assert_eq!(events[1], Event::Text("b"));

let deterministic = Options { profile: Profile::Deterministic, ..Options::default() };
assert_eq!(encode(&events, deterministic)?, b"\xa2\x61a\x81\x02\x61b\x01");

// The key 1 repeats in a longer head.
assert_eq!(
    validate(b"\xa2\x01\x02\x18\x01\x03", Options::default()),
    Err(Error { kind: Kind::Duplicate, offset: 3 }),
);
# Ok::<(), Error>(())
```

## Choose a profile

| Profile | Reader | Writer |
| --- | --- | --- |
| `General` | Accepts any valid encoding | Shortest heads and floats; lengths, chunks and order as given |
| `Deterministic` | Accepts only the encoding of RFC 8949 section 4.2.1 | Writes that encoding from events in any order and form |
| `Structural` | Delivers every well-formed item, with a verdict on validity | Passes repeated keys and any content of tags 2 and 3 |

A valid item has no two equal keys in one map, and tags 2 and 3 hold byte
strings. Keys are compared by value. Head widths, chunks and indefinite
lengths do not count, `-0.0` equals `0.0`, and a number under tag 2 or 3
equals the integer of the same value. The content of every other tag is
the caller's to check. NaNs compare by sign and extended significand under
[verified erratum 8589](https://www.rfc-editor.org/errata/eid8589). Use
`with_nan_policy(NaNKeyPolicy::IgnoreSign)` on both reader and writer when
processing older records that compare only the significand.

## What it reads and writes

| Job | Items |
| --- | --- |
| Check one item | `validate` |
| Read one item | `Reader::new`, `next_event`, `finish` |
| Read a sequence of items | `Reader::item`, `finish_item` |
| Find the place and head width of an event | `Reader::next_located` |
| Learn whether a structural item is valid | `Reader::validity` |
| Write events | `encode`, `encode_into`, `Writer::event` |
| Write a large integer | `Writer::integer`, `Writer::bignum` |
| Reproduce the head widths of an existing encoding | `Writer::event_as` |

Treat the events of a reader as unconfirmed until it returns `Ok(None)` or
`finish` succeeds. A refused write restores the caller's buffer.

## Reuse and streaming

- Select a definite text key with `Reader::field`. The call validates the
  suffix before returning the borrowed `Item`. Replay it with `Writer::item`.
- Pass `Workspace` bounds to `Decoder::prepare` and `Encoder::prepare`.
  Reserve the destination separately. Both retain scratch across calls
  including refusals. Inspect heap capacity with `workspace_bytes` and
  free it with `release`.
- Feed arbitrary transport chunks to `Sequence` for RFC 8742 records.
  Check `finish` at EOF. Split records use a retained staging buffer.
  Use `Fragments` for a single large string without retaining the body.
- Use `Writer::direct` for definite events in deterministic key order.
  The scratch destination holds keys of open maps. Use `forward` for
  provisional forwarding of an existing encoding. A sink error stops
  publication immediately and can leave a visible prefix.
- Use `transcode_into` to preserve widths or normalize a complete item.
  Use `staged` to withhold all bytes until validation succeeds. The host
  controls the atomicity of its sink.

## Bounds

`Limits` holds the bytes of one input, the bytes of one output, the open
arrays, maps and tags, and the storage for map keys. Each key of an open map
costs 16 bytes and the length of its deterministic encoding. All bounds are
inclusive. The default is 8 MiB of input, 16 MiB of output, 128 levels and
16 MiB for keys. No bound protects the call stack, because nesting never
grows it.
