<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-cbor-core

Validate CBOR in fixed storage.

Use `Reader::<Fixed>::new` and `Writer::<Fixed>::new` for complete items. `Sequence` validates RFC 8742 records split across reads. `Fragments` streams one definite or chunked byte or text string with a nine-byte head buffer and four bytes of Unicode carry.

Set `Options` limits independently of buffer sizes. A failed slice write has no committed length. Discard its bytes.

Fixed arrays occupy space even on scalar input. Large limits can exceed a small stack. A split record can require a larger byte store than the same record delivered whole.

See [the example](examples/thin-rust-cbor-core-portable.rs) and
[resource choices](OPTIMIZATIONS.md).

```sh
cargo run --release -p thin-rust-cbor-core --example thin-rust-cbor-core-portable
```
