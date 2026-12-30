<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-cddl

Validate records against compiled CDDL.

Compile once with `Schema::compile`. Call `Schema::validate` with a rule name and wire storage for each record. The supported subset of RFC 8610 with RFC 9682 grammar corrections uses definitions in dependency order, decimal integers, inclusive ranges, literal unescaped text, `uint`, `nint`, `int`, `bool`, `true`, `false`, `nil`, `null`, `float`, `tstr` and `bstr`. Apply `.size` to strings or unsigned integers. Use the number sign followed by `6.n(type)` for tags and `/` for alternatives with disjoint initial event classes.

Use definite arrays with a final optional, zero-or-more or one-or-more element. Maps take unsigned, literal text or bare text labels and optional fields. References name earlier rules. Unsupported grammar and overlapping alternatives return source offsets.

The subset excludes recursive rules, computed keys, indefinite containers and overlapping choices. Wire integers are native CBOR major types zero and one. The validator treats tags as explicit schema nodes.

See [the example](examples/thin-rust-cddl-portable.rs) and
[resource choices](OPTIMIZATIONS.md).

```sh
cargo run --release -p thin-rust-cddl --example thin-rust-cddl-portable
```
