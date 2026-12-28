// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The two keys, signing and verification.

use core::fmt;
use core::hash::{Hash, Hasher};
use core::hint::black_box;
use core::sync::atomic::{Ordering, compiler_fence};

use thin_rust_block::{SecretArray, SecretBytes};
use thin_rust_hex::Lower;
use thin_rust_sha2::Sha512;

use crate::cover::covered;
use crate::field::{bytes, words};
use crate::point::{Extended, has_small_order};
use crate::signature::sized;
use crate::{
    EncodedVerificationError, PUBLIC_KEY_LENGTH, SECRET_KEY_LENGTH, Signature, SignatureError,
    multiply, scalar,
};

/// A public key: a point of the curve and the 32 bytes that encode it.
///
/// Two keys are equal when their bytes are. `Debug` shows the bytes in lowercase
/// hexadecimal.
#[derive(Clone, Copy)]
pub struct VerifyingKey {
    encoded: [u8; PUBLIC_KEY_LENGTH],
    /// `Z` is 1.
    point: Extended,
}

impl VerifyingKey {
    /// Reads the encoding of a point by RFC 8032, section 5.1.3.
    ///
    /// A point of small order is a point and is read. [`Self::is_weak`] tells it,
    /// and no signature holds under it.
    ///
    /// # Errors
    ///
    /// [`SignatureError::InvalidPublicKey`] when `y` is not below `p`, when no
    /// point of the curve has this `y`, or when `x` is 0 and the sign bit is set.
    pub fn from_bytes(bytes: &[u8; PUBLIC_KEY_LENGTH]) -> Result<Self, SignatureError> {
        let point = Extended::decode_public(bytes).ok_or(SignatureError::InvalidPublicKey)?;
        Ok(Self {
            encoded: *bytes,
            point,
        })
    }

    /// The bytes of the key.
    #[must_use]
    pub const fn to_bytes(&self) -> [u8; PUBLIC_KEY_LENGTH] {
        self.encoded
    }

    /// The bytes of the key.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; PUBLIC_KEY_LENGTH] {
        &self.encoded
    }

    /// Whether the point has small order, so that 8 times it is the neutral
    /// point. Eight keys do. None of them comes from [`SigningKey`].
    #[must_use]
    pub fn is_weak(&self) -> bool {
        has_small_order(&self.encoded)
    }

    /// Checks a signature by the verification rule in the documentation of the crate.
    ///
    /// Every input is public, and the time depends on all of them.
    ///
    /// # Errors
    ///
    /// The first of these that applies:
    ///
    /// 1. [`SignatureError::NonCanonicalS`]: `S` is not below the group order;
    /// 2. [`SignatureError::InvalidR`]: `R` is not the encoding of a point;
    /// 3. [`SignatureError::SmallOrder`]: this key or `R` has small order;
    /// 4. [`SignatureError::Mismatch`]: the equation does not hold.
    pub fn verify_strict(
        &self,
        message: &[u8],
        signature: &Signature,
    ) -> Result<(), SignatureError> {
        self.verify_strict_parts(&[message], signature)
    }

    /// Checks the literal concatenation of the parts, in order, with no separators.
    /// All inputs are public. Parts may be empty and an empty list means an
    /// empty message. Part boundaries do not contribute to the signature.
    ///
    /// # Errors
    ///
    /// The same refusals in the same order as [`Self::verify_strict`].
    pub fn verify_strict_parts(
        &self,
        parts: &[&[u8]],
        signature: &Signature,
    ) -> Result<(), SignatureError> {
        verify_strict_with(&self.encoded, signature, |s, r| self.check(s, r, parts))
    }

    /// Prepares an independent public key for repeated strict verification.
    /// The returned key holds extra storage inline and can outlive this key.
    /// Preparing a weak key leaves every signature under it invalid.
    #[must_use]
    pub fn prepare(&self) -> PreparedVerifyingKey {
        PreparedVerifyingKey {
            encoded: self.encoded,
            multiples: multiply::odd_multiples(self.point),
        }
    }

    fn check(&self, s: &[u64; 4], r: &[u8; 32], parts: &[&[u8]]) -> bool {
        equation_holds(
            s,
            r,
            &self.encoded,
            &multiply::odd_multiples(self.point),
            parts,
        )
    }

    /// The same as [`Self::verify_strict`]. There is one rule.
    ///
    /// # Errors
    ///
    /// Those of [`Self::verify_strict`].
    pub fn verify(&self, message: &[u8], signature: &Signature) -> Result<(), SignatureError> {
        self.verify_strict(message, signature)
    }

    /// Checks a signature under a key given by its bytes. Every input is public,
    /// and the time depends on all of them.
    ///
    /// It accepts what [`Self::from_bytes`] and [`Self::verify_strict`] accept
    /// together, and decides on small order by the bytes alone. All 14 strings
    /// that stand for one of the eight points of small order count, also those
    /// that are not canonical: `y` of `p` or `p + 1`, and `x = 0` with the sign bit
    /// set.
    ///
    /// A caller who must tell a string that is not canonical from a canonical
    /// one reads it with [`Self::from_bytes`], which refuses each of these six
    /// strings with [`SignatureError::InvalidPublicKey`]. This holds for the 32
    /// bytes of `R` as well as for the key.
    ///
    /// # Errors
    ///
    /// The first of these that applies:
    ///
    /// 1. [`EncodedVerificationError::NonCanonicalScalar`]: `S` is not below the
    ///    group order;
    /// 2. [`EncodedVerificationError::SmallOrderKey`]: the key stands for a point
    ///    of small order;
    /// 3. [`EncodedVerificationError::SmallOrderNonce`]: `R` stands for a point of
    ///    small order;
    /// 4. [`EncodedVerificationError::EquationFailed`]: the key or `R` is not the
    ///    encoding of a point, or the equation does not hold.
    pub fn verify_encoded_strict(
        public_key: &[u8; PUBLIC_KEY_LENGTH],
        message: &[u8],
        signature: &Signature,
    ) -> Result<(), EncodedVerificationError> {
        Self::verify_encoded_strict_parts(public_key, &[message], signature)
    }

    /// Checks the literal concatenation of the parts under an encoded public key.
    /// All inputs are public. Empty parts contribute no bytes. The empty list
    /// is an empty message.
    ///
    /// # Errors
    ///
    /// The same refusals in the same order as [`Self::verify_encoded_strict`].
    pub fn verify_encoded_strict_parts(
        public_key: &[u8; PUBLIC_KEY_LENGTH],
        parts: &[&[u8]],
        signature: &Signature,
    ) -> Result<(), EncodedVerificationError> {
        let s = words(signature.s_bytes());
        if !scalar::is_reduced_public(s) {
            return Err(EncodedVerificationError::NonCanonicalScalar);
        }
        if has_small_order(public_key) {
            return Err(EncodedVerificationError::SmallOrderKey);
        }
        if has_small_order(signature.r_bytes()) {
            return Err(EncodedVerificationError::SmallOrderNonce);
        }
        match Self::from_bytes(public_key) {
            Ok(key) if key.check(&s, signature.r_bytes(), parts) => Ok(()),
            _ => Err(EncodedVerificationError::EquationFailed),
        }
    }
}

/// A public key with reusable storage for repeated strict verification.
///
/// Each signature is checked independently under the rule of
/// [`VerifyingKey::verify_strict`]. Create one with [`VerifyingKey::prepare`].
pub struct PreparedVerifyingKey {
    encoded: [u8; PUBLIC_KEY_LENGTH],
    multiples: multiply::OddMultiples,
}

impl PreparedVerifyingKey {
    /// Checks one signature. All inputs are public and the time depends on them.
    ///
    /// # Errors
    ///
    /// The same refusals in the same order as [`VerifyingKey::verify_strict`].
    pub fn verify_strict(
        &self,
        message: &[u8],
        signature: &Signature,
    ) -> Result<(), SignatureError> {
        self.verify_strict_parts(&[message], signature)
    }

    /// Checks the literal concatenation of public parts with no separators.
    /// Empty parts contribute no bytes. The empty list is an empty message.
    ///
    /// # Errors
    ///
    /// The same refusals in the same order as [`VerifyingKey::verify_strict`].
    pub fn verify_strict_parts(
        &self,
        parts: &[&[u8]],
        signature: &Signature,
    ) -> Result<(), SignatureError> {
        verify_strict_with(&self.encoded, signature, |s, r| {
            equation_holds(s, r, &self.encoded, &self.multiples, parts)
        })
    }
}

impl fmt::Debug for PreparedVerifyingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PreparedVerifyingKey({})", Lower(&self.encoded))
    }
}

// The two decoded forms share every check. Defer work on the message and
// the public multiples until the scalar and small-order checks pass.
fn verify_strict_with(
    key: &[u8; 32],
    signature: &Signature,
    matches: impl FnOnce(&[u64; 4], &[u8; 32]) -> bool,
) -> Result<(), SignatureError> {
    let s = words(signature.s_bytes());
    if !scalar::is_reduced_public(s) {
        return Err(SignatureError::NonCanonicalS);
    }
    let r = signature.r_bytes();
    let small = has_small_order(key) || has_small_order(r);
    if !small && matches(&s, r) {
        // The bytes of R equal the encoding of a point, so R is one.
        return Ok(());
    }
    // Only a refusal needs the decoded R, to name its reason.
    Err(if Extended::decode_public(r).is_none() {
        SignatureError::InvalidR
    } else if small {
        SignatureError::SmallOrder
    } else {
        SignatureError::Mismatch
    })
}

/// Whether the encoding of `S·B − k·A` is the 32 bytes of `R`. Bytes that encode
/// no point equal no encoding.
fn equation_holds(
    s: &[u64; 4],
    r: &[u8; 32],
    key: &[u8; 32],
    multiples: &multiply::OddMultiples,
    parts: &[&[u8]],
) -> bool {
    let k = challenge(r, key, parts);
    multiply::difference_public(s, &k, multiples).encode() == *r
}

/// `SHA-512(R ‖ A ‖ M) mod L`.
fn challenge(r: &[u8; 32], key: &[u8; 32], parts: &[&[u8]]) -> [u64; 4] {
    let mut hasher = Sha512::new();
    hasher.update(r);
    hasher.update(key);
    update_parts(&mut hasher, parts);
    scalar::from_digest(&hasher.finalize())
}

fn update_parts(hasher: &mut Sha512, parts: &[&[u8]]) {
    for part in parts {
        hasher.update(part);
    }
}

/// Refuses a slice of another length than 32 bytes with
/// [`SignatureError::InvalidLength`], and then what [`VerifyingKey::from_bytes`]
/// refuses.
impl TryFrom<&[u8]> for VerifyingKey {
    type Error = SignatureError;

    fn try_from(bytes: &[u8]) -> Result<Self, SignatureError> {
        sized(bytes).and_then(Self::from_bytes)
    }
}

impl From<&SigningKey> for VerifyingKey {
    fn from(key: &SigningKey) -> Self {
        key.verifying_key()
    }
}

impl PartialEq for VerifyingKey {
    fn eq(&self, other: &Self) -> bool {
        self.encoded == other.encoded
    }
}

impl Eq for VerifyingKey {}

impl Hash for VerifyingKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.encoded.hash(state);
    }
}

impl fmt::Debug for VerifyingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VerifyingKey({})", Lower(&self.encoded))
    }
}

/// A secret key, expanded for signing, with its public key.
///
/// Its secrets are overwritten on drop, as far as the
/// documentation of the crate states. It has no `Clone`, so
/// that a second copy is a visible call of [`Self::from_bytes`] with
/// [`Self::as_bytes`]. `Debug` shows the public key alone.
pub struct SigningKey {
    seed: [u8; SECRET_KEY_LENGTH],
    scalar: SecretArray<u64, 4>,
    prefix: SecretBytes<32>,
    public: VerifyingKey,
}

impl SigningKey {
    /// Expands the 32 secret bytes of RFC 8032, section 5.1.5. Any 32 bytes are
    /// a key. Take them from a source of secret random bytes.
    ///
    /// The key is written once, to the place where the caller receives it.
    /// Moving it can leave a copy behind that nothing overwrites, so make it
    /// where it stays and pass it by reference.
    #[must_use]
    pub fn from_bytes(seed: &[u8; SECRET_KEY_LENGTH]) -> Self {
        covered(|| Self::expand(seed))
    }

    #[inline(never)]
    fn expand(seed: &[u8; SECRET_KEY_LENGTH]) -> Self {
        let digest = SecretArray::from_array(Sha512::digest(seed));
        let mut prefix = SecretBytes::new();
        prefix.copy_from_slice(&digest[32..]);
        let mut lower = SecretBytes::<32>::new();
        lower.copy_from_slice(&digest[..32]);
        let scalar = clamped(&lower);
        let point = multiply::base(&scalar).normalized();
        Self {
            seed: *seed,
            scalar,
            prefix,
            public: VerifyingKey {
                encoded: point.encode_normalized(),
                point,
            },
        }
    }

    /// The secret bytes that the key was made from. The caller's copy is not
    /// overwritten.
    #[must_use]
    pub const fn to_bytes(&self) -> [u8; SECRET_KEY_LENGTH] {
        self.seed
    }

    /// The secret bytes that the key was made from.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; SECRET_KEY_LENGTH] {
        &self.seed
    }

    /// The public key.
    #[must_use]
    pub const fn verifying_key(&self) -> VerifyingKey {
        self.public
    }

    /// Borrows the public key for the lifetime of this signing key.
    #[must_use]
    pub const fn as_verifying_key(&self) -> &VerifyingKey {
        &self.public
    }

    /// Signs a message by RFC 8032, section 5.1.6. The same key and message
    /// always give the same signature.
    #[must_use]
    pub fn sign(&self, message: &[u8]) -> Signature {
        self.sign_parts(&[message])
    }

    /// Signs the literal concatenation of the parts, in order, under RFC 8032.
    ///
    /// Both passes read the same immutable slices. Empty parts contribute no
    /// bytes. An empty list signs the empty message. The signature covers no
    /// part boundaries, so supply framing if the boundaries carry meaning.
    #[must_use]
    pub fn sign_parts(&self, parts: &[&[u8]]) -> Signature {
        covered(|| self.sign_inner(parts))
    }

    #[inline(never)]
    fn sign_inner(&self, parts: &[&[u8]]) -> Signature {
        let mut hasher = Sha512::new();
        hasher.update(&*self.prefix);
        update_parts(&mut hasher, parts);
        let digest = SecretArray::from_array(hasher.finalize());
        let nonce = SecretArray::from_array(scalar::from_digest(&digest));
        let r = multiply::base(&nonce).normalized().encode_normalized();
        let k = challenge(&r, &self.public.encoded, parts);
        let s = scalar::mul_add(&k, &self.scalar, &nonce);
        Signature::from_components(r, bytes(s))
    }
}

/// The secret scalar in 32 bytes: a multiple of 8 from `2^254` up to `2^255`. RFC
/// 8032, section 5.1.5, and RFC 7748, section 5, state the same rule.
pub(crate) fn clamped(bytes: &[u8; 32]) -> SecretArray<u64, 4> {
    let mut scalar = SecretArray::from_array(words(bytes));
    scalar[0] &= !7;
    scalar[3] = scalar[3] & (u64::MAX >> 1) | 1 << 62;
    scalar
}

impl Drop for SigningKey {
    /// The scalar and the prefix have a type that overwrites them.
    fn drop(&mut self) {
        self.seed = [0; SECRET_KEY_LENGTH];
        black_box(&mut self.seed);
        compiler_fence(Ordering::SeqCst);
    }
}

impl fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigningKey")
            .field("public", &self.public)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point::tests::torsion;

    const MESSAGE: &[u8] = b"message";

    /// The verdicts on `R = r·B + of_r` under `A = a·B + of_key`, with the `S`
    /// that makes `S·B = r·B + k·a·B`, for one `r`.
    fn verdict(r: u64, of_key: Extended, of_r: Extended) -> (Result<(), SignatureError>, u64) {
        let secret = [0x1234_5678_9abc_def0, 7, 7, 7];
        let point = multiply::base(&secret).add(of_key.addend()).extended();
        let point = VerifyingKey::from_bytes(&point.normalized().encode_normalized());
        let key = point.expect("a point of mixed order is a key");
        assert!(!key.is_weak());

        let nonce = [r, 0, 0, 0];
        let encoded = multiply::base(&nonce).add(of_r.addend()).extended();
        let encoded = encoded.normalized().encode_normalized();
        let k = challenge(&encoded, &key.encoded, &[MESSAGE]);
        let s = scalar::mul_add(&k, &secret, &nonce);
        let signature = Signature::from_components(encoded, bytes(s));

        let strict = key.verify_strict(MESSAGE, &signature);
        let whole = VerifyingKey::verify_encoded_strict(&key.encoded, MESSAGE, &signature);
        let same = strict.map_err(|refusal| {
            assert_eq!(refusal, SignatureError::Mismatch);
            EncodedVerificationError::EquationFailed
        });
        assert_eq!(whole, same);
        (strict, k[0] % 8)
    }

    /// The equation is `of_r + k·of_key = 0`, which a rule with the factor 8 would
    /// not see.
    #[test]
    fn the_equation_decides_on_points_of_mixed_order() {
        let eighth = torsion()
            .into_iter()
            .find(|point| {
                let four = point.projective().double().projective().double();
                four.projective().encode() != Extended::NEUTRAL.encode_normalized()
            })
            .expect("four points have order 8");
        let mut held = [0; 2];
        for r in 1..=64 {
            let (verdict, k) = verdict(r, eighth, Extended::NEUTRAL);
            assert_eq!(verdict.is_ok(), k == 0, "{r}");
            held[0] += u32::from(k == 0);

            let (verdict, k) = self::verdict(r, eighth, eighth);
            assert_eq!(verdict.is_ok(), k == 7, "{r}");
            held[1] += u32::from(k == 7);

            let (verdict, _) = self::verdict(r, Extended::NEUTRAL, eighth);
            assert_eq!(verdict, Err(SignatureError::Mismatch));
        }
        assert!(held[0] > 0 && held[1] > 0, "{held:?}");
    }
}
