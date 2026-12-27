<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-xxh64

The hash function `XXH64` as its
[specification](https://github.com/Cyan4973/xxHash/blob/dev/doc/xxhash_spec.md#xxh64-algorithm-description)
defines it. Zstandard frames store it as a checksum, and Parquet builds its
Bloom filters on it. Hash a slice at once or bytes in parts, under any seed.

The crate has no dependency, no feature and no unsafe code. It needs `core`
only and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-xxh64 = "0.1"
```

## Example

```rust
use thin_rust_xxh64::{Xxh64, hash, hash_parts};

// At once, under the seed zero.
let whole = hash(0, b"abc");
assert_eq!(whole, 0x44bc_2cf5_ad77_0999);

// One pass over borrowed parts, without joining them.
assert_eq!(hash_parts(0, b"abc".chunks(2)), whole);

// Keep a stream to inspect a prefix and continue.
let mut state = Xxh64::with_seed(0);
state.update(b"a");
assert_eq!(state.finish(), hash(0, b"a"));
state.update(b"bc");
assert_eq!(state.finish(), whole);

// A Zstandard frame stores the low four bytes, the lowest first.
assert_eq!((whole as u32).to_le_bytes(), [0x99, 0x09, 0x77, 0xad]);
```

## What it computes

`hash`, `hash_parts` and `Xxh64` give the same 64-bit word for the same seed
and bytes on every target. Parts contribute their bytes in order without
separators. The word has no byte order of its own. The format that stores
it states one.

`Xxh64` also implements `core::hash::Hasher`. The integer methods of that
trait pass bytes in the order of the target. For a result that is equal
everywhere, give it bytes alone.

`PRIME_1` is the first prime of the specification. It is public for a caller
that needs an odd multiplier of 64 bits. An encoder may use it to index a match
table.

This is not a cryptographic hash. It finds accidental damage and spreads keys
over a table. Someone who chooses the bytes can choose the result, so use
`thin-rust-sha2` against tampering.

An `Xxh64` does not overwrite the input bytes it buffers, neither after use nor
when it is dropped. Give it no secrets.

## Cost

- Hashing needs no allocation and cannot fail or panic. An iterator passed
  to `hash_parts` may itself allocate or panic.
- Whole stripes of 32 bytes are read where they lie. An `Xxh64` holds 80
  bytes, of which 32 are for an incomplete stripe.
- An input shorter than one stripe skips the four accumulators.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## Reusing a prefix

Call `state.finish_with(suffix)` to read the hash of the absorbed prefix
and a final slice. The prefix can take more updates or serve another suffix.
Complete stripes and the remaining tail after a boundary stripe stay borrowed.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0`. The three complete license texts
accompany the crate.
