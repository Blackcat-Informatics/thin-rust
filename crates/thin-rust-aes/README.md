<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-aes

AES-256 in GCM, GCM-SIV and unpadded CBC, in caller storage. GCM and GCM-SIV
authenticate a message with a nonce of 96 bits and a tag of 128 bits. Both clear
the buffer on a failed opening. CBC provides confidentiality only.

It depends on `thin-rust-block`, whose arrays clear themselves, and `thin-rust-error`.
The default feature `std` finds the instructions of the processor at run time. Without
it the crate needs `core` only and uses the instructions that the build target states.
It builds for WebAssembly. It does not build for x86-64 targets without hardware
floating point, such as `x86_64-unknown-none`.

```toml
[dependencies]
thin-rust-aes = "0.1.1"
```

## Use

```rust
use thin_rust_aes::{Aes256Gcm, Error};

// 32 bytes from a source of secret random bytes, and a nonce that never repeats.
let cipher = Aes256Gcm::new(&[7; 32]);
let nonce = [1; 12];

let mut text = *b"pay 5 to Ada";
let tag = cipher.encrypt_in_place_detached(&nonce, b"order 17", &mut text)?;
cipher.decrypt_in_place_detached(&nonce, b"order 17", &mut text, &tag)?;
assert_eq!(text, *b"pay 5 to Ada");

let refused = cipher.decrypt_in_place_detached(&nonce, b"order 18", &mut text, &tag);
assert_eq!((refused, text), (Err(Error::Authentication), [0; 12]));
# Ok::<(), Error>(())
```

The associated data, `order 17` here, are checked and not encrypted. `Aes256GcmSiv` has
the same methods.

### Keep the tag beside the ciphertext

For GCM and GCM-SIV, reserve the last 16 bytes of the buffer for the tag.
`encrypt_in_place` encrypts the prefix and writes the tag there. Give the
same layout to `decrypt_in_place`. It returns a mutable slice of the verified
plaintext and leaves the tag after it. With a 16-byte buffer the message is empty.

For one GCM message per key, `Aes256Gcm::encrypt_once_detached` and
`Aes256Gcm::decrypt_once_detached` take the key before the nonce. Use the
reusable cipher for many messages with distinct nonces.

### Exchange whole blocks with CBC

Use `Aes256Cbc` when a protocol requires CBC. An incorrect key, IV or
ciphertext can yield a successful decryption with incorrect bytes. Follow the
protocol's authentication rules. Prefer GCM or GCM-SIV for new formats.

[CTAP 2.1, section 6.5.7](https://fidoalliance.org/specs/fido-v2.1-ps-20210615/fido-client-to-authenticator-protocol-v2.1-ps-20210615.html#pinProto2)
uses a fresh unpredictable 16-byte IV followed by unpadded ciphertext.
The caller supplies the IV, the AES key and complete blocks. The following
function writes just that encrypted field. The protocol handles authentication.

```rust
use thin_rust_aes::{Aes256Cbc, InvalidBlockLength, IV_LEN};

fn encrypt_field(
    key: &Aes256Cbc,
    fresh_iv: &[u8; IV_LEN],
    field: &mut [u8; 48],
) -> Result<(), InvalidBlockLength> {
    let (prefix, text) = field.split_at_mut(IV_LEN);
    prefix.copy_from_slice(fresh_iv);
    key.encrypt_in_place(fresh_iv, text)
}
```

Both directions accept zero or more whole blocks. The IV is separate from
the input slice. Neither direction adds or strips padding. To continue the
same message in another call, pass the last ciphertext block as the next
IV. Save that block before decrypting in place.

## Which authenticated mode

| | `Aes256Gcm` | `Aes256GcmSiv` |
| --- | --- | --- |
| A nonce used twice | Shows the difference of the texts and lets an opponent forge tags | Shows whether the two messages are equal |
| Passes over a text to seal it | One | Two |
| Work for each message besides the text | One block for the tag | A new key expansion and seven blocks |
| Longest text | 2³⁶ − 32 bytes | 2³⁶ bytes |
| Longest associated data | 2⁶¹ − 1 bytes | 2³⁶ bytes |

Take GCM where a counter gives each message its nonce or where another party asks for
it. Take GCM-SIV where a nonce could repeat, as with several writers under one key or
after a restored backup.

The crate makes no nonce and no key and counts no messages. With random nonces, seal at
most 2³² messages under one GCM key. RFC 8452, section 9, states the numbers for
GCM-SIV.

## What it refuses

| Refusal | When | The buffer |
| --- | --- | --- |
| `Error::Length` from sealing | The text or the data are longer than the mode allows | Unchanged |
| `Error::Length` from opening | The same | All zeros |
| `Error::Authentication` | The tag does not belong to the key, the nonce, the data and the ciphertext | All zeros |
| `Error::Length` from a combined buffer shorter than the tag | Fewer than 16 bytes | Unchanged on sealing, all zeros on opening |
| `InvalidBlockLength` | A CBC buffer ends with a partial block | Unchanged in both directions |
| `BackendUnavailable` | `with_backend` names one that this build or processor cannot run | – |

The errors carry the codes `aes-length`, `aes-authentication` and
`aes-backend-unavailable` for the inspection of `thin-rust-error`.
CBC reports `aes-invalid-block-length` with unsigned `length` and `block_len` in bytes.

An authenticated opening decrypts while it checks the tag. Until the call returns, the buffer holds
text that is not authenticated, so share it with no other thread or process.

## Time and secrets

No branch and no address depends on a key or a text. The portable form has no table: it
computes AES on bit planes and the hash from integer products. The products need a
processor whose multiplication takes the same time for every value. The kernels use the
AES and carry-less multiply instructions. Their time does not depend on the values where
the processor promises that: on Arm that holds with the data-independent timing bit set,
and on recent Intel processors in the matching operand-independent mode. The crate sets
neither. These properties come from the way the source is written. No measurement of
timing differences and no outside review backs them.

The keys in a cipher are overwritten when it is dropped, and the keys of one GCM-SIV
message and the portable form's arrays of key stream before the call returns. Values in
registers, the copies that the compiler makes of keys on the stack and the copy that a
move of a cipher leaves behind are not. The caller clears its own copy of a key.

## Backends

These are the requirements for GCM and GCM-SIV.

| `Backend` | Instructions | Blocks in one pass |
| --- | --- | --- |
| `Portable` | None, on every target | 16 |
| `X86Aesni` | `aes`, `pclmulqdq` and `ssse3` | 8 |
| `X86Vaes` | `vaes`, `vpclmulqdq` and `avx2` as well, and 512 bits with `avx512f`, `avx512bw` and `avx512vl` | 12 or 16 |
| `Aarch64Aes` | `aes` and `neon` on little-endian 64-bit Arm | 8 |

CBC uses no polynomial multiplication. On x86-64 it needs `aes` and `ssse3`
for the single-block operations. For long decryptions it adds `vaes` and
either `avx2` or `avx512f`. Each encrypted block depends on the preceding
ciphertext, so encryption uses one block at a time.

`new` selects a backend once per key. `with_backend` takes the one that is named, to compare them.
All unsafe code stands in one module that calls these instructions. The portable form
needs none, and a WebAssembly build has the portable form alone.

No operation allocates. [OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## Specifications

The implementation follows [FIPS 197](https://doi.org/10.6028/NIST.FIPS.197-upd1)
for AES, [NIST SP 800-38A](https://doi.org/10.6028/NIST.SP.800-38A) for CBC,
[NIST SP 800-38D](https://doi.org/10.6028/NIST.SP.800-38D) for GCM and
[RFC 8452](https://www.rfc-editor.org/rfc/rfc8452) for GCM-SIV. The Rust
standard library documents the processor instructions.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
