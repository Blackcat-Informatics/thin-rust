// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The public types, written once and declared for each curve, so that a key of
//! one curve cannot meet a signature of the other.

/// Declares `SigningKey`, `VerifyingKey` and `Signature` for `$curve`.
macro_rules! curve_types {
    ($curve:ty, $module:literal) => {
        use core::fmt;
        use core::hash::{Hash, Hasher};

        use thin_rust_sha2::Sha256;

        use crate::ecdsa;
        use crate::error::{KeyError, VerifyError};
        use crate::limbs;
        use crate::point::Affine;
        use crate::secret::{COVERED, Scalar};

        /// A signature: `r ‖ s`, each in 32 bytes, most significant first.
        ///
        /// Any 64 bytes make a value. Verification decides which it accepts.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub struct Signature([u8; 64]);

        impl Signature {
            /// The signature with these bytes.
            #[must_use]
            pub const fn from_bytes(bytes: &[u8; 64]) -> Self {
                Self(*bytes)
            }

            /// The bytes `r ‖ s`.
            #[must_use]
            pub const fn to_bytes(&self) -> [u8; 64] {
                self.0
            }
        }

        /// A signing key: a number `d` between 1 and the order of the group
        /// less one.
        ///
        /// Signing is deterministic by RFC 6979 with HMAC-SHA-256: one key and
        /// one digest give one signature, whose `s` is at most half the order.
        /// No operation reads randomness.
        ///
        /// The number is overwritten where the value lies when it is dropped. A
        /// move copies it, and nothing overwrites the place that it was moved
        /// from: bind the result of [`from_bytes`](Self::from_bytes), use it by
        /// reference and let it drop where it is. The crate documentation gives
        /// the limits of the overwriting.
        pub struct SigningKey(Scalar);

        impl SigningKey {
            /// The key with the number `bytes`, most significant first. The
            /// caller draws the bytes at random and holds them as a secret.
            ///
            /// # Errors
            ///
            /// [`KeyError::ScalarOutOfRange`] for zero and for a number of at
            /// least the order of the group.
            pub fn from_bytes(bytes: &[u8; 32]) -> Result<Self, KeyError> {
                let mut scalar = Scalar(limbs::ZERO);
                let mut valid = 0;
                thin_rust_stack::covered::<COVERED>(|| {
                    valid = ecdsa::scalar_of::<$curve>(bytes, &mut scalar.0)
                });
                if valid == 0 {
                    return Err(KeyError::ScalarOutOfRange);
                }
                // The copy leaves `scalar` to be overwritten.
                Ok(Self(Scalar(scalar.0)))
            }

            /// The public key `d·G` of this key, computed at each call.
            #[must_use]
            pub fn verifying_key(&self) -> VerifyingKey {
                let mut point = <$curve as crate::curve::Curve>::G;
                thin_rust_stack::covered::<COVERED>(|| {
                    ecdsa::public_point::<$curve>(&self.0.0, &mut point)
                });
                VerifyingKey(point)
            }

            /// The signature of the SHA-256 digest of `message`.
            #[must_use]
            pub fn sign(&self, message: &[u8]) -> Signature {
                self.sign_digest(&Sha256::digest(message))
            }

            /// The signature of a digest that the caller has computed.
            ///
            /// `digest` is the SHA-256 digest of the message that the caller
            /// means to sign, computed or checked by the caller. A digest that
            /// another party chose without showing its message signs whatever
            /// message that party has in mind.
            #[must_use]
            pub fn sign_digest(&self, digest: &[u8; 32]) -> Signature {
                let mut signature = [0; 64];
                thin_rust_stack::covered::<COVERED>(|| {
                    ecdsa::sign::<$curve>(&self.0.0, digest, &mut signature)
                });
                Signature(signature)
            }
        }

        /// Shows no part of the key.
        impl fmt::Debug for SigningKey {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!($module, "::SigningKey { .. }"))
            }
        }

        /// A public key: a point of the curve other than the neutral one.
        #[derive(Clone, Copy)]
        pub struct VerifyingKey(Affine<$curve>);

        impl VerifyingKey {
            /// The key of the compressed form of SEC 1: the byte 2 or 3, which
            /// states whether `y` is even or odd, and `x` in 32 bytes, most
            /// significant first.
            ///
            /// # Errors
            ///
            /// The first of these that holds:
            /// [`KeyError::InvalidLength`] for another length than 33 bytes,
            /// [`KeyError::InvalidPrefix`] for another first byte,
            /// [`KeyError::CoordinateOutOfRange`] for an `x` of at least the
            /// prime of the field and [`KeyError::NotOnCurve`] for an `x` that
            /// no point of the curve has.
            pub fn from_bytes(bytes: &[u8]) -> Result<Self, KeyError> {
                ecdsa::decompress::<$curve>(bytes).map(Self)
            }

            /// The compressed form, which [`from_bytes`](Self::from_bytes)
            /// takes.
            #[must_use]
            pub fn to_bytes(&self) -> [u8; 33] {
                ecdsa::compress::<$curve>(&self.0)
            }

            /// The coordinates `x` and `y`, most significant byte first, as a
            /// JSON Web Key and the uncompressed form of SEC 1 hold them.
            #[must_use]
            pub fn coordinates(&self) -> ([u8; 32], [u8; 32]) {
                ecdsa::coordinates::<$curve>(&self.0)
            }

            /// Accepts a signature of the SHA-256 digest of `message` whose `s`
            /// is at most half the order, as the AT Protocol requires.
            ///
            /// With `n` the order of the group, the signature is accepted if
            /// `1 ≤ r < n`, `1 ≤ s ≤ (n − 1)/2` and the equation of FIPS
            /// 186-5, section 6.4.2, holds.
            ///
            /// # Errors
            ///
            /// The first of these that holds: [`VerifyError::ROutOfRange`] for
            /// `r = 0` or `r ≥ n`, [`VerifyError::SOutOfRange`] for `s = 0` or
            /// `s ≥ n`, [`VerifyError::HighS`] for `s > (n − 1)/2` and
            /// [`VerifyError::Mismatch`] where the equation does not hold.
            pub fn verify(&self, message: &[u8], signature: &Signature) -> Result<(), VerifyError> {
                self.verify_digest(&Sha256::digest(message), signature)
            }

            /// [`verify`](Self::verify) for a digest that the caller has
            /// computed.
            ///
            /// `digest` is the SHA-256 digest of the message in question,
            /// computed by the caller. Whoever may choose the digest can make a
            /// signature that passes without the signing key.
            ///
            /// # Errors
            ///
            /// Those of [`verify`](Self::verify).
            pub fn verify_digest(
                &self,
                digest: &[u8; 32],
                signature: &Signature,
            ) -> Result<(), VerifyError> {
                ecdsa::verify::<$curve>(&self.0, digest, &signature.0, true)
            }

            /// Accepts a signature of the SHA-256 digest of `message` with
            /// either value of `s`, as JSON Web Signatures allow.
            ///
            /// With `n` the order of the group, the signature is accepted if
            /// `1 ≤ r < n`, `1 ≤ s < n` and the equation of FIPS 186-5, section
            /// 6.4.2, holds. Where `(r, s)` passes, `(r, n − s)` passes too, so
            /// the bytes of a signature do not identify a signed message.
            ///
            /// # Errors
            ///
            /// The first of these that holds: [`VerifyError::ROutOfRange`] for
            /// `r = 0` or `r ≥ n`, [`VerifyError::SOutOfRange`] for `s = 0` or
            /// `s ≥ n` and [`VerifyError::Mismatch`] where the equation does not
            /// hold.
            pub fn verify_any_s(
                &self,
                message: &[u8],
                signature: &Signature,
            ) -> Result<(), VerifyError> {
                self.verify_digest_any_s(&Sha256::digest(message), signature)
            }

            /// [`verify_any_s`](Self::verify_any_s) for a digest that the caller
            /// has computed, under the condition of
            /// [`verify_digest`](Self::verify_digest).
            ///
            /// # Errors
            ///
            /// Those of [`verify_any_s`](Self::verify_any_s).
            pub fn verify_digest_any_s(
                &self,
                digest: &[u8; 32],
                signature: &Signature,
            ) -> Result<(), VerifyError> {
                ecdsa::verify::<$curve>(&self.0, digest, &signature.0, false)
            }
        }

        /// Two keys are equal if their compressed forms are.
        impl PartialEq for VerifyingKey {
            fn eq(&self, other: &Self) -> bool {
                self.to_bytes() == other.to_bytes()
            }
        }

        impl Eq for VerifyingKey {}

        impl Hash for VerifyingKey {
            fn hash<H: Hasher>(&self, state: &mut H) {
                self.to_bytes().hash(state);
            }
        }

        /// Shows the compressed form.
        impl fmt::Debug for VerifyingKey {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_tuple(concat!($module, "::VerifyingKey"))
                    .field(&self.to_bytes())
                    .finish()
            }
        }
    };
}

pub(crate) use curve_types;
