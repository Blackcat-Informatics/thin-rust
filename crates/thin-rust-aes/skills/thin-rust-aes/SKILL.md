---
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: CC-BY-4.0
name: thin-rust-aes
description: Seal and open AES-256-GCM or GCM-SIV records in one Rust buffer, choose between the modes and handle nonces, tags and refusals.
---

# Seal records with thin-rust-aes

Choose the mode by how the nonce is made. Take `Aes256Gcm` where a counter
gives each message its own nonce, or where a protocol asks for GCM. Take
`Aes256GcmSiv` where a nonce could repeat, as with several writers under one
key. A repeated GCM nonce lets an opponent forge tags. The crate makes no
key and no nonce. A repeated GCM-SIV nonce still shows whether two
messages are equal.

Put the tag beside the ciphertext: reserve the last 16 bytes of the buffer,
then call `encrypt_in_place` and `decrypt_in_place` on the whole buffer. Use
the detached calls when the tag is stored elsewhere. Pass the record's
identity as associated data, so that a record moved to another place is
refused.

```rust
use thin_rust_aes::{Aes256GcmSiv, Error};

#[test]
fn a_moved_record_is_refused() -> Result<(), Error> {
    let cipher = Aes256GcmSiv::new(&[7; 32]);
    let nonce = [1; 12];
    let mut record = [0; 5 + 16];
    record[..5].copy_from_slice(b"hello");
    cipher.encrypt_in_place(&nonce, b"slot 1", &mut record)?;

    let mut copy = record;
    assert_eq!(cipher.decrypt_in_place(&nonce, b"slot 1", &mut copy)?, b"hello");

    let refused = cipher.decrypt_in_place(&nonce, b"slot 2", &mut record);
    assert_eq!(refused, Err(Error::Authentication));
    assert_eq!(record, [0; 21]);
    Ok(())
}
```

The fixed key and nonce serve the test only. A refused opening clears the
buffer, so keep a copy of a ciphertext that you may need again. Share the
buffer with no other thread until the call returns. Clear your own copy of
the key.

`Aes256Cbc` gives no authentication and takes whole blocks. Give it a fresh,
unpredictable 16-byte IV for each message. A partial block returns
`InvalidBlockLength` and leaves the buffer unchanged. Use it only for
a protocol that requires it, and follow the authentication rules of that
protocol.

Put the test in `tests/records.rs` and run
`cargo test --locked --test records`. Cover a changed tag, changed
associated data and a buffer shorter than the tag.
