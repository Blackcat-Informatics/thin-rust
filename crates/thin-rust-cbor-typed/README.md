<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-cbor-typed

Borrow checked CBOR fields.

`from_slice` and `to_slice` use the default `Fixed` storage. Implement `Decode` and `Encode` to work with any wire storage. Decode a tagged RFC 8746 byte string with `TypedArray` and read one element with `bits`.

Use `Bounded` for an inclusive unsigned range and `Tagged` for an explicit tag. A conversion outside the destination range returns `Kind::Range`.

Borrowed strings require definite lengths. Fixed array decoding requires a definite element count and a default element value. Raw numeric bits retain NaN payloads.

See [the example](examples/thin-rust-cbor-typed-portable.rs) and
[resource choices](OPTIMIZATIONS.md).

```sh
cargo run --release -p thin-rust-cbor-typed --example thin-rust-cbor-typed-portable
```
