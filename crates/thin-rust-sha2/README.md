<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-sha2

SHA-224, SHA-256, SHA-384 and SHA-512 as
[FIPS 180-4](https://doi.org/10.6028/NIST.FIPS.180-4) defines them. Hash a
slice at once, a message in parts, or up to sixteen short messages together.
A digest is a plain array of bytes, and nothing allocates.

The only dependency is `thin-rust-block`, the buffer for an incomplete block.
The crate builds for `wasm32-unknown-unknown`, and
without its default feature for targets that have `core` only.

```toml
[dependencies]
thin-rust-sha2 = "0.1.2"
```

## Example

```rust
use thin_rust_sha2::{Digest, MAX_OUTPUT_LEN, Sha256, Sha256Batch, Sha512};

// At once.
let digest = Sha256::digest(b"abc");
assert_eq!(digest[..4], [0xba, 0x78, 0x16, 0xbf]);

// In parts. The split does not change the digest.
let mut hasher = Sha256::new();
hasher.update(b"a");
hasher.update(b"bc");
assert_eq!(hasher.finalize(), digest);

// With the width chosen at run time.
let mut hasher: Box<dyn Digest> = Box::new(Sha512::new());
hasher.update(b"abc");
let mut out = [0; MAX_OUTPUT_LEN];
let len = hasher.finalize_reset(&mut out);
assert_eq!(out[..len], Sha512::digest(b"abc"));

// Short messages together, returned in the order they came.
let mut batch = Sha256Batch::new();
assert_eq!(batch.push([b"a".as_slice(), b"bc"]), Ok(()));
assert_eq!(batch.push([b"def".as_slice()]), Ok(()));
let (digests, count) = batch.finish_reset();
assert_eq!(digests[..count], [digest, Sha256::digest(b"def")]);
```

## What it computes

| Type | Digest | Block | Section of FIPS 180-4 |
| --- | --- | --- | --- |
| `Sha224` | 28 bytes | 64 bytes | 6.3 |
| `Sha256` | 32 bytes | 64 bytes | 6.2 |
| `Sha384` | 48 bytes | 128 bytes | 6.5 |
| `Sha512` | 64 bytes | 128 bytes | 6.4 |

Each has `digest` for one slice, and `new`, `update` and `finalize` for a
stream. The `Digest` trait gives the streaming calls through a
`&mut dyn Digest` and can reset a hasher for the next message.

Call `finalize_reset_array` on any width for a fixed array and a fresh
message on the same execution path. Use `Digest::try_finalize_reset` with
a caller buffer. A short buffer returns `OutputTooShort` with byte counts
and preserves both buffer and message.

`Sha256::digest_many` takes a slice of borrowed messages and a mutable
slice of 32-byte output slots. It returns the number written in input
order. A short output returns `OutputTooShort` with slot counts before
any write. Extra slots keep their contents. Each group of up to sixteen
messages can run in parallel. A group containing a message longer than
503 bytes uses the single-message path for every member.

`Sha256Batch` takes sixteen messages of up to 503 bytes each, in parts if the
caller has them that way. `push` refuses a message with a `PushError` and
keeps what it has. `Full` asks the caller to empty the batch first, and
`TooLong` to hash that message alone. The error implements
`core::error::Error`. It does not implement the structured error contract of
`thin-rust-error`, so that the crate does not depend on it.
`Sha256Batch::is_parallel` reports whether a parallel path is available.

The crate hashes the bytes it is given and adds no prefix, length or label.
The two sizes shortened from
SHA-512, SHA-512/224 and SHA-512/256, are not included.

## The `std` feature

| Form | Dependency line | Paths |
| --- | --- | --- |
| Default | `thin-rust-sha2 = "0.1.2"` | Those the processor has, asked at run time |
| `core` only | `thin-rust-sha2 = { version = "0.1.2", default-features = false }` | Those the build target enables |

Both forms have the same items and give the same digests.

## Cost

- No operation allocates.
- Whole blocks are read where they lie. A hasher holds at most one partial
  block, and a batch a little more than 8 KiB inline.
- SHA-224 and SHA-256 run on the SHA extensions of x86-64 or the SHA2
  instructions of 64-bit Arm. SHA-384 and SHA-512 run on AVX-512 or the SHA512
  instructions of 64-bit Arm. Everything else runs the portable path.
- `Sha256Backend`, `Sha512Backend` and `Sha256BatchBackend` name the paths
  and force one. They can gain paths, so a `match` on them needs a wildcard
  arm.
- The crate reads no environment variable, and does not promise constant
  time. Buffered message bytes are overwritten on drop.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## Unsafe code

One private module, `src/kernel.rs`, contains the processor instructions and
the only unsafe code: the calls that enter them, each with its proof beside
it. The portable path is built on every target, and the tests compare each
other path with it. A WebAssembly build contains no unsafe code.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
