// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What each operation refuses, on both curves, and the code, the fields and the
//! text of each refusal.

#![forbid(unsafe_code)]

use thin_rust_ecdsa::{KeyError, VerifyError, p256, secp256k1};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

mod support;
use support::hex;

/// The order, the order halved, the prime, and an `x` that no point has.
struct Numbers {
    n: [u8; 32],
    half: [u8; 32],
    p: [u8; 32],
    off_curve: u8,
}

fn add(mut value: [u8; 32], amount: i16) -> [u8; 32] {
    let mut carry = amount;
    for byte in value.iter_mut().rev() {
        let sum = i16::from(*byte) + carry;
        *byte = sum.rem_euclid(256).to_le_bytes()[0];
        carry = sum.div_euclid(256);
    }
    value
}

fn small(value: u8) -> [u8; 32] {
    let mut out = [0; 32];
    out[31] = value;
    out
}

fn join(r: [u8; 32], s: [u8; 32]) -> [u8; 64] {
    let mut out = [0; 64];
    out[..32].copy_from_slice(&r);
    out[32..].copy_from_slice(&s);
    out
}

fn compressed(prefix: u8, x: [u8; 32]) -> [u8; 33] {
    let mut out = [prefix; 33];
    out[1..].copy_from_slice(&x);
    out
}

/// The cases of one curve. The two have the same rules and no common type.
macro_rules! cases {
    ($module:ident, $curve:ident, $numbers:expr) => {
        mod $module {
            use super::*;
            use thin_rust_ecdsa::$curve::{Signature, SigningKey, VerifyingKey};

            /// A signing key is a number from 1 to `n − 1`.
            #[test]
            fn a_signing_key_is_below_the_order_and_not_zero() {
                let numbers: Numbers = $numbers;
                for bytes in [[0; 32], numbers.n, add(numbers.n, 1), [0xff; 32]] {
                    assert_eq!(
                        SigningKey::from_bytes(&bytes).map(|_| ()),
                        Err(KeyError::ScalarOutOfRange)
                    );
                }
                for bytes in [small(1), add(numbers.n, -1)] {
                    let key = SigningKey::from_bytes(&bytes).unwrap();
                    let signature = key.sign(b"message");
                    assert_eq!(key.verifying_key().verify(b"message", &signature), Ok(()));
                }
            }

            #[test]
            fn a_public_key_is_refused_for_its_length_prefix_x_or_point() {
                let numbers: Numbers = $numbers;
                let good = SigningKey::from_bytes(&small(3))
                    .unwrap()
                    .verifying_key()
                    .to_bytes();
                let longer = [&good[..], &[0]].concat();
                for bytes in [&[][..], &good[..32], &longer, &[4; 65]] {
                    assert_eq!(
                        VerifyingKey::from_bytes(bytes),
                        Err(KeyError::InvalidLength {
                            expected: 33,
                            actual: bytes.len()
                        })
                    );
                }
                for prefix in [0, 1, 4, 5, 6, 0x82] {
                    let mut bytes = good;
                    bytes[0] = prefix;
                    assert_eq!(
                        VerifyingKey::from_bytes(&bytes),
                        Err(KeyError::InvalidPrefix { prefix })
                    );
                }
                for x in [numbers.p, add(numbers.p, 1), [0xff; 32]] {
                    assert_eq!(
                        VerifyingKey::from_bytes(&compressed(2, x)),
                        Err(KeyError::CoordinateOutOfRange)
                    );
                }
                for prefix in [2, 3] {
                    assert_eq!(
                        VerifyingKey::from_bytes(&compressed(prefix, small(numbers.off_curve))),
                        Err(KeyError::NotOnCurve)
                    );
                }
                // Both prefixes of an `x` give a point, the negatives of each
                // other, and each writes back its own bytes.
                let mut other = good;
                other[0] ^= 1;
                let (one, two) = (
                    VerifyingKey::from_bytes(&good).unwrap(),
                    VerifyingKey::from_bytes(&other).unwrap(),
                );
                assert_eq!((one.to_bytes(), two.to_bytes()), (good, other));
                assert_ne!(one, two);
            }

            /// `r` and `s` lie from 1 to `n − 1`, and `verify` further refuses
            /// `s` above `(n − 1)/2`.
            #[test]
            fn the_ranges_of_r_and_s_are_those_that_are_stated() {
                let numbers: Numbers = $numbers;
                let key = SigningKey::from_bytes(&small(3)).unwrap().verifying_key();
                let one = small(1);
                for r in [[0; 32], numbers.n, [0xff; 32]] {
                    // `r` is named first where both are out of range.
                    for s in [one, [0; 32]] {
                        let signature = Signature::from_bytes(&join(r, s));
                        let refused = Err(VerifyError::ROutOfRange);
                        assert_eq!(key.verify(b"", &signature), refused);
                        assert_eq!(key.verify_any_s(b"", &signature), refused);
                    }
                }
                for s in [[0; 32], numbers.n, [0xff; 32]] {
                    let signature = Signature::from_bytes(&join(one, s));
                    let refused = Err(VerifyError::SOutOfRange);
                    assert_eq!(key.verify(b"", &signature), refused);
                    assert_eq!(key.verify_any_s(b"", &signature), refused);
                }
                for (s, low) in [
                    (one, Err(VerifyError::Mismatch)),
                    (numbers.half, Err(VerifyError::Mismatch)),
                    (add(numbers.half, 1), Err(VerifyError::HighS)),
                    (add(numbers.n, -1), Err(VerifyError::HighS)),
                ] {
                    let signature = Signature::from_bytes(&join(one, s));
                    assert_eq!(key.verify(b"", &signature), low);
                    assert_eq!(key.verify_digest(&[0; 32], &signature), low);
                    let mismatch = Err(VerifyError::Mismatch);
                    assert_eq!(key.verify_any_s(b"", &signature), mismatch);
                    assert_eq!(key.verify_digest_any_s(&[0; 32], &signature), mismatch);
                }
            }

            /// Signing gives the lower `s`, its negative passes `verify_any_s`
            /// alone, and a signature holds for its message and key alone. The
            /// digest forms are the message forms of the SHA-256 digest.
            #[test]
            fn a_signature_holds_for_its_message_and_key_alone() {
                let numbers: Numbers = $numbers;
                let key = SigningKey::from_bytes(&[0x42; 32]).unwrap();
                let public = key.verifying_key();
                let other = SigningKey::from_bytes(&[0x43; 32]).unwrap().verifying_key();
                for len in [0, 1, 55, 64, 200] {
                    let message = &[0x5a; 200][..len];
                    let digest = thin_rust_sha2::Sha256::digest(message);
                    let signature = key.sign(message);
                    assert_eq!(key.sign_digest(&digest), signature);
                    assert_eq!(public.verify(message, &signature), Ok(()));
                    assert_eq!(public.verify_digest(&digest, &signature), Ok(()));

                    let bytes = signature.to_bytes();
                    let (r, s) = bytes.split_at(32);
                    assert!(*s <= numbers.half[..]);
                    // n − s, byte by byte with a borrow.
                    let mut high = numbers.n;
                    let mut borrow = 0;
                    for (high, s) in high.iter_mut().rev().zip(s.iter().rev()) {
                        let difference = i16::from(*high) - i16::from(*s) - borrow;
                        *high = difference.rem_euclid(256).to_le_bytes()[0];
                        borrow = i16::from(difference < 0);
                    }
                    let twin = Signature::from_bytes(&join(r.try_into().unwrap(), high));
                    assert_eq!(public.verify(message, &twin), Err(VerifyError::HighS));
                    assert_eq!(public.verify_any_s(message, &twin), Ok(()));
                    assert_eq!(public.verify_digest_any_s(&digest, &twin), Ok(()));

                    let mismatch = Err(VerifyError::Mismatch);
                    assert_eq!(public.verify(b"another message", &signature), mismatch);
                    assert_eq!(other.verify(message, &signature), mismatch);
                    for at in [0, 31, 32, 63] {
                        let mut changed = bytes;
                        changed[at] ^= 1;
                        let changed = Signature::from_bytes(&changed);
                        assert!(public.verify_any_s(message, &changed).is_err());
                    }
                }
            }

            /// Neither key shows more than it may.
            #[test]
            fn a_signing_key_shows_nothing() {
                let key = SigningKey::from_bytes(&[0x42; 32]).unwrap();
                assert_eq!(
                    format!("{key:?}"),
                    concat!(stringify!($curve), "::SigningKey { .. }")
                );
            }
        }
    };
}

cases!(
    of_p256,
    p256,
    Numbers {
        n: hex("ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551"),
        half: hex("7fffffff800000007fffffffffffffffde737d56d38bcf4279dce5617e3192a8"),
        p: hex("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff"),
        off_curve: 1,
    }
);

cases!(
    of_secp256k1,
    secp256k1,
    Numbers {
        n: hex("fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141"),
        half: hex("7fffffffffffffffffffffffffffffff5d576e7357a4501ddfe92f46681b20a0"),
        p: hex("fffffffffffffffffffffffffffffffffffffffffffffffffffffffefffffc2f"),
        off_curve: 5,
    }
);

/// A key of one curve does not parse or verify as one of the other by chance:
/// the signature of one does not pass under the same number on the other.
#[test]
fn the_curves_do_not_share_signatures() {
    let signature = p256::SigningKey::from_bytes(&small(7))
        .unwrap()
        .sign(b"message");
    let other = secp256k1::SigningKey::from_bytes(&small(7))
        .unwrap()
        .verifying_key();
    let signature = secp256k1::Signature::from_bytes(&signature.to_bytes());
    assert!(other.verify_any_s(b"message", &signature).is_err());
}

/// The code and the fields of an error, in order, each with the kind of its value.
#[derive(Debug, Default, PartialEq)]
struct Seen {
    code: &'static str,
    fields: Vec<Field>,
}

/// The name, the kind and the number of a field.
type Field = (&'static str, &'static str, u128);

impl<'error> ErrorVisitor<'error> for Seen {
    fn variant(&mut self, code: &'static str) {
        self.code = code;
    }

    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>) {
        let (kind, number) = match value {
            ErrorValue::Unsigned(number) => ("unsigned", number),
            ErrorValue::ByteCount(number) => ("byte count", number),
            _ => unreachable!("every field is a number"),
        };
        self.fields.push((name.unwrap_or_default(), kind, number));
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {
        unreachable!("no refusal holds a list");
    }

    fn end_list(&mut self) {
        unreachable!("no refusal holds a list");
    }

    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {
        unreachable!("no refusal holds a record");
    }

    fn end_record(&mut self) {
        unreachable!("no refusal holds a record");
    }
}

fn check(
    error: &(impl StructuredError + ToString),
    code: &'static str,
    fields: &[Field],
    text: &str,
) {
    let mut seen = Seen::default();
    error.visit(&mut seen);
    assert_eq!((seen.code, &seen.fields[..]), (code, fields));
    assert_eq!(error.to_string(), text);
}

#[test]
fn each_refusal_reports_its_code_its_fields_and_its_text() {
    check(
        &KeyError::InvalidLength {
            expected: 33,
            actual: 65,
        },
        "ecdsa-invalid-length",
        &[("expected", "byte count", 33), ("actual", "byte count", 65)],
        "expected 33 bytes and found 65",
    );
    check(
        &KeyError::InvalidPrefix { prefix: 4 },
        "ecdsa-invalid-prefix",
        &[("prefix", "unsigned", 4)],
        "a public key of this form does not begin with 4",
    );
    for (error, code, text) in [
        (
            KeyError::CoordinateOutOfRange,
            "ecdsa-coordinate-out-of-range",
            "a coordinate of the public key is not below the prime of the field",
        ),
        (
            KeyError::NotOnCurve,
            "ecdsa-not-on-curve",
            "the public key is not a point of the curve",
        ),
        (
            KeyError::ScalarOutOfRange,
            "ecdsa-scalar-out-of-range",
            "the signing key is zero or not below the order of the group",
        ),
    ] {
        check(&error, code, &[], text);
    }
    for (error, code, text) in [
        (
            VerifyError::ROutOfRange,
            "ecdsa-r-out-of-range",
            "r of the signature is zero or not below the order",
        ),
        (
            VerifyError::SOutOfRange,
            "ecdsa-s-out-of-range",
            "s of the signature is zero or not below the order",
        ),
        (
            VerifyError::HighS,
            "ecdsa-high-s",
            "s of the signature is above half the order",
        ),
        (
            VerifyError::Mismatch,
            "ecdsa-mismatch",
            "the signature does not match the public key and the message",
        ),
        (
            VerifyError::InvalidEncoding,
            "ecdsa-invalid-encoding",
            "the bytes are not a signature in DER",
        ),
    ] {
        check(&error, code, &[], text);
    }
}
