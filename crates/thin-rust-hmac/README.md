<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-hmac

HMAC-SHA-256 (FIPS 198-1), HKDF-SHA-256 (RFC 5869) and PBKDF2-HMAC-SHA-256 (RFC 8018,
section 5.2).

- **HMAC** authenticates a message. Who holds the key can make the 32-byte code of a
  message and check that a message with its code comes from a holder of the key and is
  unchanged. It hides nothing of the message.
- **HKDF** derives keys from a secret that an opponent cannot guess, such as a random
  root key or a shared secret of a key exchange. Each key is named by its `info`, and
  the bytes equal those of any conforming HKDF-SHA-256. It adds no cost to a guess, so
  it is not for passwords.
- **PBKDF2** derives a key from a password. It repeats HMAC as many times as the caller
  says, so that each guess at the password costs that much work.

**The iteration count is the caller's choice.** The crate sets no default, recommends no
number and refuses only zero. Take the highest count that the slowest device can bear,
or the one that a format states.

It depends on `thin-rust-sha2` for the hash, on `thin-rust-stack` to overwrite the stack
of each call and on `thin-rust-error` for the inspection of its refusals. It builds for
WebAssembly.

```toml
[dependencies]
thin-rust-hmac = "0.1"
```

## Use

```rust
use thin_rust_hmac::{Hmac, Pbkdf2Error, hkdf_expand, hkdf_extract, hmac, pbkdf2};

// A key from a password. The salt is different for each password.
let mut key = [0; 32];
pbkdf2(b"correct horse", b"salt of this user", 1000, &mut key)?;

// The code of a message, at once and in parts.
let code = hmac(&key, b"to: Ada, sum: 5");
let mut parts = Hmac::new(&key);
parts.update(b"to: Ada, ");
parts.update(b"sum: 5");
assert_eq!(parts.finalize_reset(), code);

// The next message under the same key.
parts.update(b"to: Bob, sum: 7");
assert_ne!(parts.finalize_reset(), code);

// A key for each entry of a store, from one root key.
let root = hkdf_extract(b"salt of this store", &key);
let (mut first, mut second) = ([0; 32], [0; 32]);
hkdf_expand(&root, b"entry 1", &mut first).expect("32 bytes are within the limit");
hkdf_expand(&root, b"entry 2", &mut second).expect("32 bytes are within the limit");
assert_ne!(first, second);
# Ok::<(), Pbkdf2Error>(())
```

`hkdf` does both steps in one call for a single output. An empty salt is the absent salt
of RFC 5869, a string of 32 zero bytes. `hkdf_expand` takes a key of any length, although
the RFC asks for at least 32 bytes. Give each use an `info` that no other use can have.
An `info` built from several fields of variable length encodes their lengths as well.

The parts of a message are joined without a mark between them. A caller that
authenticates several fields of variable length encodes their lengths as well.

Do not compare a received code by `==`. It may stop at the first difference, and the time
then shows an opponent how much of a forged code is right. Look at every byte and decide
once:

```rust
use core::hint::black_box;

fn same_code(expected: &[u8; 32], received: &[u8; 32]) -> bool {
    let pairs = expected.iter().zip(received);
    black_box(pairs.fold(0, |all, (a, b)| all | (a ^ b))) == 0
}

let code = thin_rust_hmac::hmac(b"key", b"message");
let mut forged = code;
assert!(same_code(&code, &forged));
forged[31] ^= 1;
assert!(!same_code(&code, &forged));
```

`black_box` keeps the compiler from an early end as far as it can and gives no guarantee.

## What it refuses

| Refusal of `pbkdf2` | When | Code |
| --- | --- | --- |
| `Pbkdf2Error::ZeroIterations` | The iteration count is zero | `pbkdf2-zero-iterations` |
| `Pbkdf2Error::OutputTooLong` | The output is longer than 2³² − 1 blocks of 32 bytes, the limit of RFC 8018 | `pbkdf2-output-too-long` |

| Refusal of `hkdf` and `hkdf_expand` | When | Code |
| --- | --- | --- |
| `HkdfError::OutputTooLong` | The output is longer than 255 blocks of 32 bytes, 8,160 bytes, the limit of RFC 5869 | `hkdf-output-too-long` |

The output is unchanged after a refusal. An empty output is no error. HMAC and
`hkdf_extract` take a key or a salt of any length and refuse nothing.

## Time and secrets

No branch and no address depends on the key, the password, the input key material, the
message or a digest between them. The lengths and the iteration count do show in the
time. This comes from the way the source is written. No measurement of timing
differences and no outside review backs it.

Each call overwrites its working state where that lies: the padded key, the hash states
that it copies, the digests between them, the pseudorandom key and the blocks of HKDF
and the steps of PBKDF2. Before it returns it
also overwrites the part of the stack that the work used, 3 KiB of it, or 32 KiB in a
build with debug assertions. An `Hmac` keeps its keyed states until it is dropped, and
they are then overwritten where they lie. All of this is best effort, since no safe code
can bind the compiler.

These can remain:

- the keyed states of an `Hmac`, whole, wherever the caller moved the value from. They
  are worth as much as the key. `Box::new(Hmac::new(key))`, `Some(Hmac::new(key))`, an
  array of values, `drop(value)` and `a = b.clone()` are such moves. Bind the result of
  `new` directly, use it by reference and let it drop where it is, as the example does,
  and write `a.clone_from(&b)`;
- in a build with neither optimization nor debug assertions, any working value, the key
  itself included;
- values in registers, and what belongs to the caller: the key, the password, the input
  key material, the message and the results, the key of `hkdf_extract` among them.

The overwriting of the stack is tested on x86-64 and on WebAssembly for HMAC and PBKDF2,
and on x86-64 alone for HKDF. It is tested on no other target, 64-bit Arm among them.
That test is not part of the repository.

## The `std` feature

| Form | Dependency line | SHA-256 instructions |
| --- | --- | --- |
| Default | `thin-rust-hmac = "0.1"` | Those of the processor, asked at run time |
| `core` only | `thin-rust-hmac = { version = "0.1", default-features = false }` | Those that the build target states |

Both forms have the same items and give the same results. No operation allocates or
reads an environment variable. The crate contains no unsafe code.
[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

The crate is written from FIPS 198-1, RFC 5869 and RFC 8018, under the rewrite procedure
of its repository.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
