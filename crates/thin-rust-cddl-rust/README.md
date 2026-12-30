<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-cddl-rust

Generate a typed Rust record from CDDL.

Pass a compiled schema, root rule, ASCII model name and `core::fmt::Write` destination to `generate`. Compile the emitted model with `thin-rust-cbor-typed` and `thin-rust-cbor-derive`. The application needs no schema parser.

Generate a flat array or an integer-labelled map of required unsigned integers, unsigned ranges, text, bytes, booleans, floats and null. Each generated field name includes its position or label.

Optional, nested, tagged and choice fields and exact string sizes require schema validation. Generation refuses them with `Error::Unsupported`. The generator checks the model name before emission.

See [the example](examples/thin-rust-cddl-rust-portable.rs) and
[resource choices](OPTIMIZATIONS.md).

```sh
cargo run --release -p thin-rust-cddl-rust --example thin-rust-cddl-rust-portable
```
