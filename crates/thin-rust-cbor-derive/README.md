<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-cbor-derive

Derive codecs with explicit wire labels.

Add `#[derive(Encode, Decode)]` and select `#[cbor(array)]` for named fields in declaration order, `#[cbor(map)]` for named fields with integer labels or `#[cbor(index)]` for a unit enum. Mark each map field or variant with `#[cbor(1)]` using its own unsigned decimal label. Use the package name `thin_rust_cbor_typed` in the consuming crate.

A record may declare one borrowing lifetime. Duplicate labels, conflicting representations, unlabelled map fields and unsupported shapes are compile errors.

Arrays and maps have definite lengths and require every declared field. The derive refuses generic parameters other than one lifetime. Changing an array field position changes its meaning.

See [the example](examples/thin-rust-cbor-derive-portable.rs) and
[resource choices](OPTIMIZATIONS.md).

```sh
cargo run --release -p thin-rust-cbor-derive --example thin-rust-cbor-derive-portable
```
