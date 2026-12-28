<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-ed25519

Ed25519 signatures as [RFC 8032](https://www.rfc-editor.org/rfc/rfc8032) defines
them, under one strict verification rule, and the function X25519 of
[RFC 7748](https://www.rfc-editor.org/rfc/rfc7748). The crate is written from
these specifications. It makes no random bytes: the caller supplies each
secret key.

## Use

The crate has no unsafe code, needs `core` only and builds for
`wasm32-unknown-unknown`. The default feature `std` passes to `thin-rust-sha2`,
which then looks for a faster SHA-512 on the processor. It adds no item and
changes no result.

```toml
[dependencies]
thin-rust-ed25519 = "0.1"
```

```rust
use thin_rust_ed25519::{Signature, SignatureError, SigningKey, VerifyingKey};

// Take these 32 bytes from a source of secret random bytes.
let key = SigningKey::from_bytes(&[7; 32]);
let message = b"pay 5 to Ada";
let sent = (key.verifying_key().to_bytes(), key.sign(message).to_bytes());

// The other side reads the bytes and checks them.
let public = VerifyingKey::from_bytes(&sent.0)?;
let signature = Signature::from_bytes(&sent.1);
public.verify_strict(message, &signature)?;
assert_eq!(
    public.verify_strict(b"pay 9 to Ada", &signature),
    Err(SignatureError::Mismatch),
);
# Ok::<(), SignatureError>(())
```

### Separate buffers and repeated checks

Use `sign_parts` when a message spans several slices. Both signing passes
read the same immutable list. The signature covers exactly the bytes in
order. An empty list signs the empty message. If field boundaries matter,
include lengths or other framing in the bytes.

```rust
use thin_rust_ed25519::{SignatureError, SigningKey, VerifyingKey};

let key = SigningKey::from_bytes(&[7; 32]);
let payload = b"data";
let length = (payload.len() as u64).to_le_bytes();
let parts: [&[u8]; 2] = [&length, payload];
let signature = key.sign_parts(&parts);
let wire = signature.as_bytes();
assert_eq!(wire[..32], *signature.r_bytes());

let public = key.as_verifying_key();
public.verify_strict_parts(&parts, &signature)?;
assert_eq!(
    VerifyingKey::verify_encoded_strict_parts(public.as_bytes(), &parts, &signature),
    Ok(()),
);
let prepared = public.prepare();
prepared.verify_strict_parts(&parts, &signature)?;
prepared.verify_strict(b"next", &key.sign(b"next"))?;
# Ok::<(), SignatureError>(())
```

Use `verify_encoded_strict_parts` to keep the refusals of
`verify_encoded_strict`. A prepared key instead uses the refusals of
`verify_strict`. Each check is independent. Preparation uses more inline
storage and lets a series of checks under the same key share the setup.

`x25519` gives a public key for the coordinate 9, and a shared secret for the
public key of the other party. Refuse a result of zeros where the protocol
requires a contribution of both sides, and hash the result before use as a key.

## The verification rule

RFC 8032 leaves choices to a verifier. This crate has one rule, and `verify` and
`verify_strict` are the same. A signature `R ‖ S` on `M` under the key `A` holds
when all of these do:

1. `S` is below the group order `L`.
2. `R` and `A` are canonical encodings of points on the curve.
3. Neither of the two points has small order.
4. The encoding of `S·B − k·A` is the 32 bytes of `R`, for
   `k = SHA-512(R ‖ A ‖ M) mod L`. The factor 8 that the RFC also admits is not
   used.

A key that is a sum of a point of large order and one of small order is not
refused as such. The equation decides.

A verifier with another rule can disagree with this one on a signature that was
made to divide them. Signatures from an honest signer hold under each rule.

## Refusals

Each function returns the first refusal that applies.

| `VerifyingKey::verify_strict` | Meaning |
| --- | --- |
| `NonCanonicalS` | `S` is not below the group order |
| `InvalidR` | `R` is not the encoding of a point |
| `SmallOrder` | The key or `R` has small order |
| `Mismatch` | The equation does not hold |

`VerifyingKey::from_bytes` refuses with `InvalidPublicKey` what is not the
encoding of a point. It reads a key of small order, which `is_weak` tells. A
slice of another length is refused with `InvalidLength`.

| `VerifyingKey::verify_encoded_strict` | Meaning |
| --- | --- |
| `NonCanonicalScalar` | `S` is not below the group order |
| `SmallOrderKey` | The key stands for a point of small order |
| `SmallOrderNonce` | `R` stands for a point of small order |
| `EquationFailed` | The key or `R` encodes no point, or the equation does not hold |

This form takes the bytes of the key. It accepts the same signatures, and it
decides on small order by the bytes, so that a form that is not canonical is
named as well. The refusals implement `StructuredError` of `thin-rust-error`.

## Secrets

- Key expansion, signing and `x25519` are written so that no branch and no memory
  address depends on a secret. The compiled code has not been examined for that
  property, and the compiler does not promise it.
- Verification handles public data, and its time varies.
- Dropping a `SigningKey` overwrites its secrets. Key expansion, signing and
  `x25519` overwrite the stack that their steps used before they return. Both
  are best effort in safe Rust, since the compiler does not promise to keep the
  stores.
- The overwrite is tested on x86-64, on 32-bit x86 and in WebAssembly. It has
  not been run on 64-bit Arm or any other target, where the steps can use more
  stack than an operation overwrites.
- On the tested targets, what can remain is the copy that moving a `SigningKey` leaves behind, the
  caller's own copies of a seed or a shared secret, and values in processor
  registers. Make a key where it stays and pass it by reference. A build with
  neither optimization nor debug assertions uses more stack than an operation
  overwrites.
- `Debug` of a `SigningKey` shows the public key alone. There is no `Clone`.

## Cost

No operation allocates. In a build with debug assertions, key expansion, signing
and `x25519` overwrite 48 KiB of stack, so a thread that calls them needs a stack
of at least 56 KiB. The multiples of the base point take 30 KiB of
constants, or 37.5 KiB on a 32-bit target and WebAssembly. No environment
variable is read. [OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
