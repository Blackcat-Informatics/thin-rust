<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-ecdsa

ECDSA with SHA-256 (FIPS 186-5) over P-256, also called secp256r1, and over secp256k1.
These are the two curves that the AT Protocol signs with.

- **Signing** is deterministic by RFC 6979: one key and one message give one signature,
  and no randomness is read.
- **A signature** is 64 bytes, `r ‖ s`. **A public key** is the 33-byte compressed form.
  Nothing allocates.
- **Verification** has two rules, one that refuses the upper half of `s` and one that
  accepts both halves.

It depends on `thin-rust-sha2` for the hash, on `thin-rust-hmac` for the nonce, on
`thin-rust-stack` to overwrite the stack of secret work and on `thin-rust-error` for the
inspection of its refusals. It builds for WebAssembly.

```toml
[dependencies]
thin-rust-ecdsa = "0.1"
```

## Use

```rust
use thin_rust_ecdsa::p256::{Signature, SigningKey, VerifyingKey};

// 32 random bytes that the caller has drawn and keeps secret.
let key = SigningKey::from_bytes(&[7; 32])?;
let public: [u8; 33] = key.verifying_key().to_bytes();
let signature: [u8; 64] = key.sign(b"a commit").to_bytes();

// The other side parses the public key once and verifies.
let public = VerifyingKey::from_bytes(&public)?;
assert!(public.verify(b"a commit", &Signature::from_bytes(&signature)).is_ok());
# Ok::<(), thin_rust_ecdsa::KeyError>(())
```

The module `secp256k1` has the same three types. A key of one curve cannot meet a
signature of the other: the types differ.

`sign_digest`, `verify_digest` and `verify_digest_any_s` take a SHA-256 digest of 32
bytes. The caller of these computes the digest from the message, or checks it against the
message. Whoever may choose a digest for `verify_digest` can make a signature that passes
without the signing key, and whoever may choose one for `sign_digest` has a signature of
a message of their own.

## What is accepted

With `n` the order of the group:

| Method | `r` | `s` |
| --- | --- | --- |
| `verify`, `verify_digest` | `1 ≤ r < n` | `1 ≤ s ≤ (n − 1)/2` |
| `verify_any_s`, `verify_digest_any_s` | `1 ≤ r < n` | `1 ≤ s < n` |

`verify` is the rule of the AT Protocol for its signed data. `verify_any_s` serves
formats that state no such rule, such as JSON Web Signatures. Under it the bytes of a
signature do not identify a signed message, since `(r, n − s)` passes where `(r, s)`
does.

| Refusal | When | Code |
| --- | --- | --- |
| `KeyError::InvalidLength` | A public key has another length than 33 bytes | `ecdsa-invalid-length` |
| `KeyError::InvalidPrefix` | Its first byte is neither 2 nor 3 | `ecdsa-invalid-prefix` |
| `KeyError::CoordinateOutOfRange` | Its `x` is not below the prime of the field | `ecdsa-coordinate-out-of-range` |
| `KeyError::NotOnCurve` | No point of the curve has its `x` | `ecdsa-not-on-curve` |
| `KeyError::ScalarOutOfRange` | A signing key is zero or at least `n` | `ecdsa-scalar-out-of-range` |
| `VerifyError::ROutOfRange` | `r` is zero or at least `n` | `ecdsa-r-out-of-range` |
| `VerifyError::SOutOfRange` | `s` is zero or at least `n` | `ecdsa-s-out-of-range` |
| `VerifyError::HighS` | `s` is above `(n − 1)/2`, under `verify` and `verify_digest` | `ecdsa-high-s` |
| `VerifyError::Mismatch` | The signature is not one of this key on this message | `ecdsa-mismatch` |

`VerifyingKey::coordinates` gives `x` and `y` in 32 bytes each, most significant first, as
a JSON Web Key and the uncompressed form of SEC 1 hold them.

The crate reads no DER, no PEM, no JSON Web Key and no uncompressed point. A caller with
the two coordinates of a key forms the compressed bytes from `x` and the parity of `y`,
and compares `y` itself where it must hold that `y` lies on the curve.

## Time and secrets

Signing and the derivation of a public key run in time that does not depend on the
key. The scalar arithmetic reads its tables whole and chooses by mask. Every signature
derives the same number of RFC 6979 nonce candidates and chooses the first valid one by
mask. A second round runs only if none is valid or `r` or `s` is zero, with a chance
below `2^−127`.

The claim covers the source. It needs a compiler that keeps the masks and a processor
that multiplies in constant time, which some small processors and a WebAssembly engine
do not promise. Power use, radiation and induced faults are outside it. Making a key
shows whether its bytes are valid, and verification takes variable time on public inputs.
[OPTIMIZATIONS](OPTIMIZATIONS.md#timing-check) describes the check.

Dropping a `SigningKey` overwrites its scalar in place. Calls that use the
scalar also write zeros to 16 KiB of stack space, or 64 KiB with debug
assertions. The compiler determines which storage this covers. Copies can
remain on the stack, in registers and where a key was moved from. The caller
remains responsible for the original key bytes.

## The `std` feature

| Form | Dependency line | SHA-256 instructions |
| --- | --- | --- |
| Default | `thin-rust-ecdsa = "0.1"` | Those of the processor, asked at run time |
| `core` only | `thin-rust-ecdsa = { version = "0.1", default-features = false }` | Those that the build target states |

Both forms have the same items and give the same results. No operation allocates or reads
an environment variable. The crate contains no unsafe code.
[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements and the size of the tables.

The crate is written from FIPS 186-5, SP 800-186, SEC 1, SEC 2, RFC 6979 and the
addition formulas in [IACR ePrint 2015/1060](https://eprint.iacr.org/2015/1060),
under the rewrite procedure of its
repository.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
