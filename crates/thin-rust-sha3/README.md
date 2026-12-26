<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-sha3

SHA3-224, SHA3-256, SHA3-384, SHA3-512, `SHAKE128` and `SHAKE256` as
[FIPS 202](https://doi.org/10.6028/NIST.FIPS.202) defines them. Hash a slice
at once or a message in parts, and take as many output bytes of a SHAKE
function as you need. A digest is a plain array of bytes, and nothing
allocates.

The crate depends on `thin-rust-block` alone and has no feature and no unsafe
code. It needs `core` only and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-sha3 = "0.1"
```

## Example

```rust
use thin_rust_sha3::{Sha3_256, Shake128, Shake256};

// At once.
let digest = Sha3_256::digest(b"abc");
assert_eq!(digest[..4], [0x3a, 0x98, 0x5d, 0xa7]);

// In parts. The split does not change the digest.
let mut hasher = Sha3_256::new();
hasher.update(b"a");
hasher.update(b"bc");
assert_eq!(hasher.finalize(), digest);

// Output of a chosen length.
let mut key = [0; 64];
Shake256::digest(b"abc", &mut key);

// Output in parts, for as long as it is needed.
let mut sponge = Shake128::new();
sponge.update(b"seed");
let mut reader = sponge.finalize();
let mut draw = [0; 3];
for _ in 0..100 {
    reader.squeeze(&mut draw);
}
```

## What it computes

| Type | Output | Rate | Section of FIPS 202 |
| --- | --- | --- | --- |
| `Sha3_224` | 28 bytes | 144 bytes | 6.1 |
| `Sha3_256` | 32 bytes | 136 bytes | 6.1 |
| `Sha3_384` | 48 bytes | 104 bytes | 6.1 |
| `Sha3_512` | 64 bytes | 72 bytes | 6.1 |
| `Shake128` | any length | 168 bytes | 6.2 |
| `Shake256` | any length | 136 bytes | 6.2 |

The four hashers are `Sha3<OUT>` with the digest length in bytes, and each has
`digest`, `new`, `update` and `finalize`. A SHAKE function is `Shake<128>` or
`Shake<256>`. `finalize` turns it into a `ShakeReader`, whose `squeeze` gives
the next output bytes. Another length or strength does not build.

A message is a whole number of bytes. The crate adds no prefix, length or
label beyond the padding of the specification, and no operation can fail. It
has no trait that chooses a function at run time.

## Cost

- No operation allocates.
- A hasher holds the state of 200 bytes, a buffer of 168 bytes for an
  incomplete block and the number of bytes in it. Whole blocks of an input are
  added to the state from where they lie.
- Every target runs the same code.
- The crate reads no environment variable, and does not promise constant time.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## Secrets

The state of a hasher, a sponge or a reader and the incomplete block are
overwritten on drop, and a hasher and a sponge overwrite them as soon as
`finalize` has read them. Each run
of the permutation overwrites its workspace.

The code is written to keep those stores: the array goes through `black_box`
and a compiler fence follows. `black_box` is best effort and does not bind the
compiler. Copies that the compiler makes in registers or on the stack are out
of reach, a digest or an output is the caller's to erase, and the crate does
not promise that no trace of a message stays in memory.
