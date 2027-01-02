<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-ecdsa

ECDSA (FIPS 186-5) over four curves. It signs and verifies with SHA-256 over P-256, also
called secp256r1, and over secp256k1, the two curves that the AT Protocol signs with. It
verifies with SHA-384 over P-384 and with SHA-512 over P-521, which X.509 certificates
also use.

On P-256 and secp256k1:

- **Signing** is deterministic by RFC 6979: one key and one message give one signature,
  and no randomness is read.
- **A signature** is 64 bytes, `r ‖ s`. **A public key** is the 33-byte compressed form.
- **Verification** has two rules, one that refuses the upper half of `s` and one that
  accepts both halves.

On P-384 and P-521:

- **Verification** only. No key of these curves is made and nothing is signed.
- **A public key** is the uncompressed point of SEC 1, as a certificate holds it.
  **A signature** is `r ‖ s` or the DER structure of X.509, which is read strictly.

Nothing allocates.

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

## P-384 and P-521

```rust
use thin_rust_ecdsa::KeyError;
use thin_rust_ecdsa::p384::{Signature, VerifyingKey};

// A key is 97 bytes: the byte 4, then x and y. This point is not on the curve.
let key = VerifyingKey::from_uncompressed(&[4; 97]);
assert_eq!(key.map(|_| ()), Err(KeyError::NotOnCurve));

// A signature in DER is SEQUENCE { r INTEGER, s INTEGER }.
let signature = Signature::from_der(&[0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x02])?;
assert_eq!(signature.to_bytes()[47], 1);
assert_eq!(signature.to_bytes()[95], 2);
# Ok::<(), thin_rust_ecdsa::VerifyError>(())
```

`VerifyingKey::verify` takes a message and hashes it with SHA-384. `verify_digest` takes
the 48 bytes of the digest, under the same care as on the other curves.
`Signature::from_bytes` takes `r ‖ s` in 96 bytes.

The module `p521` has the same two types. An integer there takes 66 bytes, a key 133 and
a signature of two integers 132. Its hash is SHA-512, and `verify_digest` takes the 64
bytes of the digest.

`from_der` reads one form of a signature. It refuses a length written in more bytes than
it needs, a negative integer, an integer with a leading zero that it does not need and
any byte after the structure. An integer in that form with more bytes than the order,
of any length, is out of range.

## What is accepted

With `n` the order of the group:

| Method | `r` | `s` |
| --- | --- | --- |
| `verify`, `verify_digest` on P-256 and secp256k1 | `1 ≤ r < n` | `1 ≤ s ≤ (n − 1)/2` |
| `verify_any_s`, `verify_digest_any_s` | `1 ≤ r < n` | `1 ≤ s < n` |
| `verify`, `verify_digest` on P-384 and P-521 | `1 ≤ r < n` | `1 ≤ s < n` |

`verify` is the rule of the AT Protocol for its signed data. `verify_any_s` serves
formats that state no such rule, such as JSON Web Signatures. Under it the bytes of a
signature do not identify a signed message, since `(r, n − s)` passes where `(r, s)`
does. P-384 and P-521 have that rule alone, which is the one of X.509.

| Refusal | When | Code |
| --- | --- | --- |
| `KeyError::InvalidLength` | A public key has another length than 33 bytes, or than 97 on P-384 and 133 on P-521 | `ecdsa-invalid-length` |
| `KeyError::InvalidPrefix` | Its first byte is neither 2 nor 3, or is not 4 on P-384 and P-521 | `ecdsa-invalid-prefix` |
| `KeyError::CoordinateOutOfRange` | A coordinate is not below the prime of the field | `ecdsa-coordinate-out-of-range` |
| `KeyError::NotOnCurve` | No point of the curve has its `x`, or its `x` and `y` are no point of the curve | `ecdsa-not-on-curve` |
| `KeyError::ScalarOutOfRange` | A signing key is zero or at least `n` | `ecdsa-scalar-out-of-range` |
| `VerifyError::ROutOfRange` | `r` is zero or at least `n`, or has more bytes in DER than `n` | `ecdsa-r-out-of-range` |
| `VerifyError::SOutOfRange` | `s` is zero or at least `n`, or has more bytes in DER than `n` | `ecdsa-s-out-of-range` |
| `VerifyError::HighS` | `s` is above `(n − 1)/2`, under `verify` and `verify_digest` | `ecdsa-high-s` |
| `VerifyError::Mismatch` | The signature is not one of this key on this message | `ecdsa-mismatch` |
| `VerifyError::InvalidEncoding` | The bytes are not the DER form of a signature and nothing more | `ecdsa-invalid-encoding` |

`VerifyingKey::coordinates` gives `x` and `y` in 32 bytes each, most significant first, as
a JSON Web Key and the uncompressed form of SEC 1 hold them.

On P-256 and secp256k1 the crate reads no DER and no uncompressed point. A caller with
the two coordinates of a key forms the compressed bytes from `x` and the parity of `y`,
and compares `y` itself where it must hold that `y` lies on the curve. On P-384 and
P-521 it reads no compressed point. It reads no PEM and no JSON Web Key on any curve.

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

| Form | Dependency line | Instructions for its hashes |
| --- | --- | --- |
| Default | `thin-rust-ecdsa = "0.1"` | Those of the processor, asked at run time |
| `core` only | `thin-rust-ecdsa = { version = "0.1", default-features = false }` | Those that the build target states |

Both forms have the same items and give the same results. No operation allocates or reads
an environment variable. The crate contains no unsafe code.
[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements and the size of the tables.

The crate is written from FIPS 186-5, SP 800-186, SEC 1, SEC 2, RFC 6979, the
structure of a signature in RFC 3279, the DER rules of ITU-T X.690 and the addition
formulas in [IACR ePrint 2015/1060](https://eprint.iacr.org/2015/1060), under the
rewrite procedure of its repository. The formulas for a point of P-384 or P-521 are
derived in the source from the tangent and the chord of the curve.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
