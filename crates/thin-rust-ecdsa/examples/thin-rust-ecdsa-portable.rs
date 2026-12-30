// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Sign a message on each curve, verify it with the parsed public key and see a
//! changed message and a wrong key refused.

#![forbid(unsafe_code)]

use thin_rust_ecdsa::{KeyError, VerifyError, p256, secp256k1};

macro_rules! round_trip {
    ($curve:ident) => {{
        let key = $curve::SigningKey::from_bytes(&[7; 32])?;
        let signature = key.sign(b"a commit");
        let public = $curve::VerifyingKey::from_bytes(&key.verifying_key().to_bytes())?;
        assert_eq!(public.verify(b"a commit", &signature), Ok(()));
        assert_eq!(
            public.verify(b"another", &signature),
            Err(VerifyError::Mismatch)
        );
        let refused = $curve::SigningKey::from_bytes(&[0; 32]).map(|_| ());
        assert_eq!(refused, Err(KeyError::ScalarOutOfRange));
    }};
}

fn main() -> Result<(), KeyError> {
    round_trip!(p256);
    round_trip!(secp256k1);
    Ok(())
}
