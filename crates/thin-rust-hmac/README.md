<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-hmac

HMAC-SHA-256 (FIPS 198-1) and PBKDF2-HMAC-SHA-256 (RFC 8018, section 5.2).

- **HMAC** authenticates a message. Who holds the key can make the 32-byte code of a
  message and check that a message with its code comes from a holder of the key and is
  unchanged. It hides nothing of the message.
- **PBKDF2** derives a key from a password. It repeats HMAC as many times as the caller
  says, so that each guess at the password costs that much work.

**The iteration count is the caller's choice.** The crate sets no default, recommends no
number and refuses only zero. Take the highest count that the slowest device can bear,
or the one that a format states.

It depends on `thin-rust-sha2` for the hash and on `thin-rust-error` for the inspection
of its refusals. It builds for WebAssembly.

```toml
[dependencies]
thin-rust-hmac = "0.1"
```

## Use

```rust
use thin_rust_hmac::{Hmac, Pbkdf2Error, hmac, pbkdf2};

// A key from a password. The salt is different for each password.
let mut key = [0; 32];
pbkdf2(b"correct horse", b"salt of this user", 1000, &mut key)?;

// The code of a message, at once and in parts.
let code = hmac(&key, b"to: Ada, sum: 5");
let keyed = Hmac::new(&key);
let mut parts = keyed.clone();
parts.update(b"to: Ada, ");
parts.update(b"sum: 5");
assert_eq!(parts.finalize(), code);

// The next message under the same key.
let mut parts = keyed;
parts.update(b"to: Bob, sum: 7");
assert_ne!(parts.finalize(), code);
# Ok::<(), Pbkdf2Error>(())
```

The parts of a message are joined without a mark between them. A caller that
authenticates several fields of variable length encodes their lengths as well. Compare
a received code in a time that does not depend on the place of the first difference,
which `==` on arrays does not promise.

## What it refuses

| Refusal of `pbkdf2` | When | Code |
| --- | --- | --- |
| `Pbkdf2Error::ZeroIterations` | The iteration count is zero | `pbkdf2-zero-iterations` |
| `Pbkdf2Error::OutputTooLong` | The output is longer than 2³² − 1 blocks of 32 bytes, the limit of RFC 8018 | `pbkdf2-output-too-long` |

The output is unchanged after a refusal. An empty output is no error. HMAC takes a key
of any length and refuses nothing.

## Time and secrets

No branch and no address depends on the key, the password, the message or a digest
between them. The lengths and the iteration count do show in the time. This comes from
the way the source is written. No measurement of timing differences and no outside
review backs it.

Overwritten after use are the block with the padded key, the digest of a long key, the
keyed hash states and their copies, the inner digest and the block of PBKDF2 output in
work. Not overwritten are values in registers, copies that the compiler makes, the copy
that a move of an `Hmac` leaves behind, and what a compression in `thin-rust-sha2` keeps
on the stack or in registers while it works. The caller clears its own key, password and
derived key. The crate documentation has the complete list.

## The `std` feature

| Form | Dependency line | SHA-256 instructions |
| --- | --- | --- |
| Default | `thin-rust-hmac = "0.1"` | Those of the processor, asked at run time |
| `core` only | `thin-rust-hmac = { version = "0.1", default-features = false }` | Those that the build target states |

Both forms have the same items and give the same results. No operation allocates or
reads an environment variable. The crate contains no unsafe code.
[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

The crate is written from FIPS 198-1 and RFC 8018, under the rewrite procedure of its
repository.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
