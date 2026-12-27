<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-fnv

FNV-1a with 64 bits, the hash of Fowler, Noll and Vo as
[RFC 9923](https://www.rfc-editor.org/rfc/rfc9923) describes it. It gives a
short text a stable 64-bit name, at run time or at compile time.

The crate has no dependency, no feature and no unsafe code. It needs `core`
only and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-fnv = "0.1"
```

## Example

```rust
use thin_rust_fnv::{BASIS, fnv1a64, fold};

// At compile time.
const FOOBAR: u64 = fnv1a64(b"foobar");
assert_eq!(FOOBAR, 0x8594_4171_f739_67e8);

// In parts, from one state to the next.
assert_eq!(fold(fold(BASIS, b"foo"), b"bar"), FOOBAR);

// A sequence of texts, with a separator that no text in UTF-8 contains.
let sequence = |texts: &[&str]| {
    texts.iter().fold(BASIS, |state, text| fold(fold(state, text.as_bytes()), &[0xff]))
};
assert_ne!(sequence(&["ab", "c"]), sequence(&["a", "bc"]));
```

## Items

| Item | What it is |
| --- | --- |
| `fnv1a64(bytes)` | The published hash |
| `fold(state, bytes)` | The state after `bytes`, from any state before them |
| `fold_parts(state, parts)` | One hash of the fragments in order |
| `fold_many(state, suffixes, out)` | One hash per suffix from the same state, with surplus slots unchanged |
| `BASIS` | The offset basis, which is the state before the first byte |
| `PRIME` | The FNV prime for 64 bits |

The state is also the result, so a running hash is a plain `u64`. The result
is the same on every target.

This is not a cryptographic hash, and it is easy to make two texts with one
result. Compare the texts themselves where a wrong match would do harm.

## Cost

One exclusive or and one multiplication for each byte, one byte after the
other. The folds need no heap. A short output rejects the batch before writing. For more than a few dozen bytes
`thin-rust-xxh64` is faster. [OPTIMIZATIONS](OPTIMIZATIONS.md) gives the
measurements.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0`. The three complete license texts
accompany the crate.
