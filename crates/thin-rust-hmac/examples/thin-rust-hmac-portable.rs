// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Authenticate a message in parts, derive a key from a password and see a count of
//! zero refused.

#![forbid(unsafe_code)]

use thin_rust_hmac::{Hmac, Pbkdf2Error, hmac, pbkdf2};

fn main() -> Result<(), Pbkdf2Error> {
    // Test case 2 of RFC 4231.
    let code = hmac(b"Jefe", b"what do ya want for nothing?");
    assert_eq!(code[..4], [0x5b, 0xdc, 0xc1, 0x46]);

    let mut parts = Hmac::new(b"Jefe");
    parts.update(b"what do ya want ");
    parts.update(b"for nothing?");
    assert_eq!(parts.finalize_reset(), code);

    // The first example of RFC 7914, section 11.
    let mut key = [0; 64];
    pbkdf2(b"passwd", b"salt", 1, &mut key)?;
    assert_eq!(key[..4], [0x55, 0xac, 0x04, 0x6e]);
    assert_eq!(key[60..], [0xd3, 0xa1, 0x97, 0x83]);

    let mut kept = [7; 4];
    let refused = pbkdf2(b"passwd", b"salt", 0, &mut kept);
    assert_eq!((refused, kept), (Err(Pbkdf2Error::ZeroIterations), [7; 4]));
    Ok(())
}
