// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The public types of a curve that is verified only, declared once for each
//! such curve.

/// Declares `Signature` and `VerifyingKey` for the curve in `CURVE`, whose
/// integers take `$bytes` bytes, with the hash `$hash` of `$digest` bytes.
macro_rules! wide_types {
    ($bytes:literal, $hash:ident, $digest:literal) => {
        /// The two integers `r` and `s` of a signature, each of the bytes of
        /// the order with the most significant byte first.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub struct Signature([u8; 2 * $bytes]);

        impl Signature {
            /// The signature that `bytes` hold: `r`, then `s`. The integers
            /// are checked when the signature is verified.
            #[must_use]
            pub const fn from_bytes(bytes: &[u8; 2 * $bytes]) -> Self {
                Self(*bytes)
            }

            /// `r`, then `s`.
            #[must_use]
            pub const fn to_bytes(&self) -> [u8; 2 * $bytes] {
                self.0
            }

            /// The signature that `der` holds as
            /// `SEQUENCE { r INTEGER, s INTEGER }`, the form of X.509 and of
            /// RFC 3279.
            ///
            /// # Errors
            ///
            /// - [`VerifyError::InvalidEncoding`](crate::VerifyError::InvalidEncoding)
            ///   where `der` is not that structure in DER and nothing more: a
            ///   length in a longer form than needed, a negative integer, an
            ///   integer with a leading zero that it does not need, or bytes
            ///   after the structure.
            /// - [`VerifyError::ROutOfRange`](crate::VerifyError::ROutOfRange)
            ///   or [`VerifyError::SOutOfRange`](crate::VerifyError::SOutOfRange)
            ///   where an integer has more bytes than the order, whatever
            ///   its length.
            pub fn from_der(der: &[u8]) -> Result<Self, crate::VerifyError> {
                let mut bytes = [0; 2 * $bytes];
                crate::wide::der_signature(der, &mut bytes)?;
                Ok(Self(bytes))
            }
        }

        /// A public key: a point of the curve.
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        pub struct VerifyingKey(crate::wide::Point<N>);

        impl VerifyingKey {
            /// The key that `bytes` hold in the uncompressed form of SEC 1:
            /// the byte `0x04`, then `x` and `y`.
            ///
            /// # Errors
            ///
            /// - [`KeyError::InvalidLength`](crate::KeyError::InvalidLength)
            ///   where `bytes` has another length.
            /// - [`KeyError::InvalidPrefix`](crate::KeyError::InvalidPrefix)
            ///   where the first byte is not `0x04`.
            /// - [`KeyError::CoordinateOutOfRange`](crate::KeyError::CoordinateOutOfRange)
            ///   where a coordinate is not below the prime of the field.
            /// - [`KeyError::NotOnCurve`](crate::KeyError::NotOnCurve) where
            ///   the point is not on the curve.
            pub fn from_uncompressed(bytes: &[u8]) -> Result<Self, crate::KeyError> {
                CURVE.point(bytes).map(Self)
            }

            /// The uncompressed form of SEC 1.
            #[must_use]
            pub fn to_uncompressed(&self) -> [u8; 1 + 2 * $bytes] {
                let mut out = [0; 1 + 2 * $bytes];
                if let Some((prefix, rest)) = out.split_first_mut() {
                    *prefix = 4;
                    CURVE.coordinates(&self.0, rest);
                }
                out
            }

            /// Verifies `signature` on the hash of `message`, in variable
            /// time. An `s` above half the order is accepted, as X.509 does.
            ///
            /// # Errors
            ///
            /// - [`VerifyError::ROutOfRange`](crate::VerifyError::ROutOfRange)
            ///   or [`VerifyError::SOutOfRange`](crate::VerifyError::SOutOfRange)
            ///   where an integer is zero or not below the order.
            /// - [`VerifyError::Mismatch`](crate::VerifyError::Mismatch) where
            ///   the signature is not one of this key on this message.
            pub fn verify(
                &self,
                message: &[u8],
                signature: &Signature,
            ) -> Result<(), crate::VerifyError> {
                self.verify_digest(&thin_rust_sha2::$hash::digest(message), signature)
            }

            /// Verifies `signature` on a digest that the caller computed, in
            /// variable time.
            ///
            /// # Errors
            ///
            /// Those of [`verify`](Self::verify).
            pub fn verify_digest(
                &self,
                digest: &[u8; $digest],
                signature: &Signature,
            ) -> Result<(), crate::VerifyError> {
                CURVE.verify(&self.0, digest, &signature.0)
            }
        }

        impl core::fmt::Debug for VerifyingKey {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str("VerifyingKey(")?;
                for byte in self.to_uncompressed() {
                    write!(f, "{byte:02x}")?;
                }
                f.write_str(")")
            }
        }
    };
}

pub(crate) use wide_types;
