// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What holds for the readers of ECDSA keys and signatures on any bytes. The fuzz
//! target and the corpus test both call it.

use thin_rust_ecdsa::{VerifyError, p256, p384, p521, secp256k1};

/// The order of the group of P-256, as its upper and its lower half.
pub const P256_ORDER: (u128, u128) = (
    0xffff_ffff_0000_0000_ffff_ffff_ffff_ffff,
    0xbce6_faad_a717_9e84_f3b9_cac2_fc63_2551,
);

/// The order of the group of secp256k1, as its upper and its lower half.
pub const SECP256K1_ORDER: (u128, u128) =
    (u128::MAX - 1, 0xbaae_dce6_af48_a03b_bfd2_5e8c_d036_4141);

/// The order of the group of P-384, most significant byte first.
pub const P384_ORDER: [u8; 48] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xc7, 0x63, 0x4d, 0x81, 0xf4, 0x37, 0x2d, 0xdf,
    0x58, 0x1a, 0x0d, 0xb2, 0x48, 0xb0, 0xa7, 0x7a, 0xec, 0xec, 0x19, 0x6a, 0xcc, 0xc5, 0x29, 0x73,
];

/// The order of the group of P-521, most significant byte first.
pub const P521_ORDER: [u8; 66] = [
    0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xfa, 0x51, 0x86, 0x87, 0x83, 0xbf, 0x2f, 0x96, 0x6b, 0x7f, 0xcc, 0x01, 0x48, 0xf7, 0x09,
    0xa5, 0xd0, 0x3b, 0xb5, 0xc9, 0xb8, 0x89, 0x9c, 0x47, 0xae, 0xbb, 0x6f, 0xb7, 0x1e, 0x91, 0x38,
    0x64, 0x09,
];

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

/// The refusal that the range of `r` or `s` calls for, where each has the bytes of `order`.
fn wide_range(signature: &[u8], order: &[u8]) -> Option<VerifyError> {
    let inside = |part: &[u8]| part.iter().any(|byte| *byte != 0) && part < order;
    let (r, s) = signature.split_at(order.len());
    if !inside(r) {
        Some(VerifyError::ROutOfRange)
    } else if !inside(s) {
        Some(VerifyError::SOutOfRange)
    } else {
        None
    }
}

/// The one DER form of the two integers of `signature`, each in half of it.
/// `None` where a length does not fit the two forms that such a signature needs.
fn wide_der(signature: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    let (r, s) = signature.split_at(signature.len() / 2);
    for part in [r, s] {
        let zeros = part.iter().take_while(|byte| **byte == 0).count();
        let digits = part.get(zeros..)?;
        // A zero stands before a byte whose top bit is set, and for zero itself.
        let pad = digits.first().is_none_or(|byte| *byte >= 0x80);
        body.push(0x02);
        body.push(u8::try_from(digits.len() + usize::from(pad)).ok()?);
        if pad {
            body.push(0);
        }
        body.extend_from_slice(digits);
    }
    let length = u8::try_from(body.len()).ok()?;
    let mut der = vec![0x30];
    if length >= 0x80 {
        der.push(0x81);
    }
    der.push(length);
    der.extend_from_slice(&body);
    Some(der)
}

/// The message of a signature in DER, which takes all the bytes after a key.
pub const WIDE_MESSAGE: &[u8] = b"a message";

macro_rules! wide {
    ($curve:ident, $order:expr, $width:literal, $data:expr) => {{
        let data: &[u8] = $data;
        let (encoded, rest) = data.split_at(data.len().min(1 + 2 * $width));
        let key = $curve::VerifyingKey::from_uncompressed(encoded);
        assert_eq!(key, $curve::VerifyingKey::from_uncompressed(encoded));
        let der = $curve::Signature::from_der(rest);
        if let Ok(signature) = &der {
            assert_eq!(wide_der(&signature.to_bytes()).as_deref(), Some(rest));
        }
        let raw = rest
            .split_first_chunk::<{ 2 * $width }>()
            .map(|(bytes, message)| ($curve::Signature::from_bytes(bytes), message));
        if let Some((signature, _)) = &raw {
            assert_eq!(signature.to_bytes()[..], rest[..2 * $width]);
        }
        if let Ok(key) = key {
            assert_eq!(key.to_uncompressed()[..], *encoded);
            let der = der.ok().map(|signature| (signature, WIDE_MESSAGE));
            for (signature, message) in der.into_iter().chain(raw) {
                let result = key.verify(message, &signature);
                assert_eq!(key.verify(message, &signature), result);
                let refusal = result.err().filter(|error| *error != VerifyError::Mismatch);
                assert_eq!(refusal, wide_range(&signature.to_bytes(), &$order));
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
/// For P-384 and P-521 the bytes are an uncompressed key and what follows it. A key
/// gives the same outcome when it is read again, and an accepted key is written as it
/// was read. A signature that is read from DER has those bytes as its one DER form.
/// Under an accepted key, what follows is verified as a signature in DER on
/// [`WIDE_MESSAGE`], and as the two integers of a signature on the message after them.
/// Each is refused for the range of `r` or `s` exactly where that one is zero or not
/// below the order.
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
    wide!(p384, P384_ORDER, 48, data);
    wide!(p521, P521_ORDER, 66, data);
}
