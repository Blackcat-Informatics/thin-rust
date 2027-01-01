// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What holds for the readers of ECDSA keys and signatures on any bytes. The fuzz
//! target and the corpus test both call it.

use thin_rust_ecdsa::{VerifyError, p256, secp256k1};

/// The order of the group of P-256, as its upper and its lower half.
pub const P256_ORDER: (u128, u128) = (
    0xffff_ffff_0000_0000_ffff_ffff_ffff_ffff,
    0xbce6_faad_a717_9e84_f3b9_cac2_fc63_2551,
);

/// The order of the group of secp256k1, as its upper and its lower half.
pub const SECP256K1_ORDER: (u128, u128) =
    (u128::MAX - 1, 0xbaae_dce6_af48_a03b_bfd2_5e8c_d036_4141);

/// `r` and `s`, each as its upper and its lower half.
fn parts(signature: &[u8; 64]) -> [(u128, u128); 2] {
    let (halves, _) = signature.as_chunks::<16>();
    let number = |at: usize| {
        (
            u128::from_be_bytes(halves[at]),
            u128::from_be_bytes(halves[at + 1]),
        )
    };
    [number(0), number(2)]
}

/// The refusal that the range of `r` or `s` calls for.
fn range(signature: &[u8; 64], order: (u128, u128)) -> Option<VerifyError> {
    let inside = |part: (u128, u128)| part > (0, 0) && part < order;
    let [r, s] = parts(signature);
    if !inside(r) {
        Some(VerifyError::ROutOfRange)
    } else if !inside(s) {
        Some(VerifyError::SOutOfRange)
    } else {
        None
    }
}

macro_rules! curve {
    ($curve:ident, $order:expr, $encoded:expr, $bytes:expr, $at:expr, $change:expr, $message:expr) => {{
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
            let refusal = any.err().filter(|error| *error != VerifyError::Mismatch);
            assert_eq!(refusal, range($bytes, $order));
        }

        let mut secret = [0; 32];
        secret.copy_from_slice(&$encoded[1..]);
        if let Ok(secret) = $curve::SigningKey::from_bytes(&secret) {
            let public = secret.verifying_key();
            let mut made = secret.sign($message).to_bytes();
            let signature = $curve::Signature::from_bytes(&made);
            assert_eq!(public.verify($message, &signature), Ok(()));
            assert_eq!(public.verify_any_s($message, &signature), Ok(()));

            // The equation holds for the order less `s` too.
            let (upper, lower) = parts(&made)[1];
            let (lower, borrow) = $order.1.overflowing_sub(lower);
            let upper = $order.0 - upper - u128::from(borrow);
            let mut twin = made;
            twin[32..48].copy_from_slice(&upper.to_be_bytes());
            twin[48..].copy_from_slice(&lower.to_be_bytes());
            let twin = $curve::Signature::from_bytes(&twin);
            assert_eq!(public.verify($message, &twin), Err(VerifyError::HighS));
            assert_eq!(public.verify_any_s($message, &twin), Ok(()));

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
/// differs from the other one only in its refusal of a high `s`. `r` or `s` is refused
/// for its range exactly where it is zero or not below the order.
///
/// A signature that the crate makes is accepted. It is refused once one of its bytes, or
/// the message, is changed. With the order less `s` in place of `s`, only the rule for
/// the lower half refuses it.
///
/// # Panics
///
/// Panics when one of these does not hold.
pub fn check(data: &[u8]) {
    if let Some((encoded, rest)) = data.split_first_chunk::<33>()
        && let Some((bytes, rest)) = rest.split_first_chunk::<64>()
        && let [at, change, message @ ..] = rest
    {
        curve!(p256, P256_ORDER, encoded, bytes, *at, *change, message);
        curve!(
            secp256k1,
            SECP256K1_ORDER,
            encoded,
            bytes,
            *at,
            *change,
            message
        );
    }
}
