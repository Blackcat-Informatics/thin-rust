<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-sha1

SHA-1 as [FIPS 180-4](https://doi.org/10.6028/NIST.FIPS.180-4) defines it,
for the formats and protocols that require it. Hash a slice at once or a
message in parts. A digest is an array of 20 bytes, and nothing allocates.

## SHA-1 is not collision resistant

Two different messages with the same digest can be made on purpose. Do not
use SHA-1 for signatures, certificates or any identity of data that someone
else chooses. It remains fit for:

- reading and writing a format that names it, such as Git object names and
  OpenPGP version 4 key fingerprints;
- a protocol or language that names it, such as the `SHA1()` function of
  SPARQL;
- finding accidental damage or repeats among data that no one chooses against
  you, such as an identifier of a record that your own program made.

`thin-rust-sha2` serves a new design.

## Use

The only dependency is `thin-rust-block`, the buffer for an incomplete block.
The crate builds for `wasm32-unknown-unknown`, and without its default feature
for targets that have `core` only.

```toml
[dependencies]
thin-rust-sha1 = "0.1.1"
```

```rust
use thin_rust_sha1::Sha1;

// At once.
let digest = Sha1::digest(b"abc");
assert_eq!(digest[..4], [0xa9, 0x99, 0x3e, 0x36]);

// In parts. The split does not change the digest.
let mut hasher = Sha1::new();
hasher.update(b"a");
hasher.update(b"bc");
assert_eq!(hasher.finalize_reset(), digest);

// The same hasher takes the next message.
hasher.update(b"abc");
assert_eq!(hasher.finalize(), digest);

// Independent messages, in order.
let mut out = [[0; Sha1::OUTPUT_LEN]; 2];
assert_eq!(Sha1::digest_many_into(&[b"abc", b""], &mut out), Ok(()));
assert_eq!(out, [digest, Sha1::digest(b"")]);
```

The crate hashes the bytes it is given and adds no prefix, length or label.
`digest_many_into` selects the execution path once and leaves spare slots
untouched. A short destination returns `OutputTooShort` before any write.
`Sha1Backend::digest_many_into` returns `None` for an unavailable path.

## The `std` feature

| Form | Dependency line | Paths |
| --- | --- | --- |
| Default | `thin-rust-sha1 = "0.1.1"` | Those the processor has, asked at run time |
| `core` only | `thin-rust-sha1 = { version = "0.1.1", default-features = false }` | Those the build target enables |

Both forms have the same items and give the same digests.

## Cost

- No operation allocates.
- Whole blocks are read where they lie. A hasher holds its state and at most
  one partial block.
- The SHA extensions of x86-64 or the SHA1 instructions of 64-bit Arm run
  where the processor has them. Everything else runs the portable path.
- `Sha1Backend` names the paths and forces one. It can gain paths, so a
  `match` on it needs a wildcard arm.
- The crate reads no environment variable, and does not promise constant time.
  Buffered message bytes are overwritten on drop.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## Unsafe code

One private module, `src/kernel.rs`, contains the processor instructions and
the only unsafe code: the call that enters them, with its proof beside it. The
portable path is built on every target, and the tests compare each other path
with it. A WebAssembly build contains no unsafe code.
