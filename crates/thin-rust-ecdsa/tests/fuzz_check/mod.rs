// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What holds for the readers of ECDSA keys and signatures on any bytes. The fuzz
//! target and the corpus test both call it.

use thin_rust_ecdsa::{VerifyError, p256, secp256k1};

macro_rules! curve {
    ($curve:ident, $encoded:expr, $bytes:expr, $at:expr, $change:expr, $message:expr) => {{
        let signature = $curve::Signature::from_bytes($bytes);
        assert_eq!(signature.to_bytes(), *$bytes);
        let key = $curve::VerifyingKey::from_bytes($encoded);
        let again = $curve::VerifyingKey::from_bytes($encoded);
        assert_eq!(key.as_ref().err(), again.as_ref().err());
        if let Ok(key) = key {
            assert_eq!(key.to_bytes(), *$encoded);
            let lower = key.verify($message, &signature);
            assert_eq!(key.verify($message, &signature), lower);
            let any = key.verify_any_s($message, &signature);
            assert!(any == lower || lower == Err(VerifyError::HighS));
        }

        let mut secret = [0; 32];
        secret.copy_from_slice(&$encoded[1..]);
        if let Ok(secret) = $curve::SigningKey::from_bytes(&secret) {
            let public = secret.verifying_key();
            let mut made = secret.sign($message).to_bytes();
            let signature = $curve::Signature::from_bytes(&made);
            assert_eq!(public.verify($message, &signature), Ok(()));
            assert_eq!(public.verify_any_s($message, &signature), Ok(()));
            if $change != 0 {
                let other = [$message, &[$change]].concat();
                assert!(public.verify_any_s(&other, &signature).is_err());
                made[usize::from($at) % 64] ^= $change;
                let altered = $curve::Signature::from_bytes(&made);
                assert!(public.verify($message, &altered).is_err());
            }
        }
    }};
}

/// Reads a key, a signature, the place and the value of a change, and a message.
///
/// A key and a signature from any bytes give the same outcome when they are read again.
/// An accepted key is written as it was read, and the rule for the lower half of `s`
/// differs from the other one only in its refusal of a high `s`. A signature that the
/// crate makes is accepted, and is refused once one of its bytes, or the message, is
/// changed.
///
/// # Panics
///
/// Panics when one of these does not hold.
pub fn check(data: &[u8]) {
    if let Some((encoded, rest)) = data.split_first_chunk::<33>()
        && let Some((bytes, rest)) = rest.split_first_chunk::<64>()
        && let [at, change, message @ ..] = rest
    {
        curve!(p256, encoded, bytes, *at, *change, message);
        curve!(secp256k1, encoded, bytes, *at, *change, message);
    }
}
