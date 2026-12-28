// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The two public types: the limits, the refusals and the comparison of tags.

use core::fmt;
use core::hint::black_box;

use crate::kernel::{Gcm, Siv};
use crate::{Backend, BackendUnavailable, Error, KEY_LEN, NONCE_LEN, TAG_LEN};

/// A limit in bytes, or the longest slice of a target that cannot hold so many.
const fn limit(bytes: u64) -> usize {
    // The comparison goes through the wider of the two types.
    if bytes as u128 > usize::MAX as u128 {
        usize::MAX
    } else {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the value fits, as compared"
        )]
        let bytes = bytes as usize;
        bytes
    }
}

/// Refuses lengths, in bytes, beyond the limits of a mode.
const fn check(aad: usize, a_max: usize, text: usize, p_max: usize) -> Result<(), Error> {
    if aad > a_max || text > p_max {
        return Err(Error::Length);
    }
    Ok(())
}

/// Whether two tags are equal, in time that does not depend on where they differ.
fn authenticate(expected: &[u8; TAG_LEN], received: &[u8; TAG_LEN]) -> Result<(), Error> {
    // One number holds every difference, and a comparison with zero shows no place.
    if black_box(u128::from_ne_bytes(*expected) ^ u128::from_ne_bytes(*received)) == 0 {
        Ok(())
    } else {
        Err(Error::Authentication)
    }
}

/// Clears the buffer of an opening that failed.
fn cleared_on_failure(buffer: &mut [u8], opened: Result<(), Error>) -> Result<(), Error> {
    if opened.is_err() {
        buffer.fill(0);
    }
    opened
}

/// The methods that both modes share.
macro_rules! aead {
    ($name:ident, $keys:ident, $text:expr, $aad:expr) => {
        impl $name {
            /// The longest plaintext in bytes that the specification allows, or the
            /// longest slice where `usize` cannot hold that number.
            pub const P_MAX: usize = limit($text);
            /// The longest associated data in bytes that the specification allows,
            /// or the longest slice where `usize` cannot hold that number.
            pub const A_MAX: usize = limit($aad);

            /// Expands a key for the fastest backend that this build and processor
            /// have. The choice is made here, once for the key.
            #[must_use]
            pub fn new(key: &[u8; KEY_LEN]) -> Self {
                $keys::fastest(key, Self)
            }

            /// Expands a key for the named backend, to compare backends or to time
            /// them. Each gives the same results.
            ///
            /// # Errors
            ///
            /// [`BackendUnavailable`] where this build or this processor cannot run
            /// it.
            pub fn with_backend(
                key: &[u8; KEY_LEN],
                backend: Backend,
            ) -> Result<Self, BackendUnavailable> {
                $keys::of(key, backend, Self)
            }

            /// Encrypts the prefix of `buffer` and writes its tag in the last
            /// [`TAG_LEN`] bytes. Reserve these bytes before calling.
            ///
            /// # Errors
            ///
            /// Returns [`Error::Length`] without writing if the tag space is
            /// missing or a message limit is exceeded.
            pub fn encrypt_in_place(
                &self,
                nonce: &[u8; NONCE_LEN],
                aad: &[u8],
                buffer: &mut [u8],
            ) -> Result<(), Error> {
                let (text, tag) = buffer
                    .split_last_chunk_mut::<TAG_LEN>()
                    .ok_or(Error::Length)?;
                *tag = self.encrypt_in_place_detached(nonce, aad, text)?;
                Ok(())
            }

            /// Opens ciphertext followed by its tag. Returns the plaintext
            /// prefix and leaves the tag in the suffix.
            ///
            /// # Errors
            ///
            /// Returns [`Error::Length`] for a missing tag or excessive length,
            /// or [`Error::Authentication`] for a mismatch. Both failures clear
            /// the entire buffer, including the tag.
            pub fn decrypt_in_place<'a>(
                &self,
                nonce: &[u8; NONCE_LEN],
                aad: &[u8],
                buffer: &'a mut [u8],
            ) -> Result<&'a mut [u8], Error> {
                if buffer.len() < TAG_LEN {
                    buffer.fill(0);
                    return Err(Error::Length);
                }
                let (text, tag) = buffer
                    .split_last_chunk_mut::<TAG_LEN>()
                    .ok_or(Error::Length)?;
                self.decrypt_in_place_detached(nonce, aad, text, tag)
                    .inspect_err(|_| tag.fill(0))?;
                Ok(text)
            }

            /// Encrypts the buffer in place and gives the tag of the ciphertext and
            /// the associated data.
            ///
            /// # Errors
            ///
            /// [`Error::Length`] where the buffer is longer than
            /// [`P_MAX`](Self::P_MAX) or `aad` than [`A_MAX`](Self::A_MAX). The
            /// buffer is then unchanged.
            pub fn encrypt_in_place_detached(
                &self,
                nonce: &[u8; NONCE_LEN],
                aad: &[u8],
                buffer: &mut [u8],
            ) -> Result<[u8; TAG_LEN], Error> {
                check(aad.len(), Self::A_MAX, buffer.len(), Self::P_MAX)?;
                Ok(self.0.run(nonce, aad, buffer, None))
            }

            /// Decrypts the buffer in place if the tag belongs to it, the nonce and
            /// the associated data.
            ///
            /// # Errors
            ///
            /// [`Error::Authentication`] where the tag does not match, and
            /// [`Error::Length`] where the buffer is longer than
            /// [`P_MAX`](Self::P_MAX) or `aad` than [`A_MAX`](Self::A_MAX). Every
            /// byte of the buffer is then zero.
            pub fn decrypt_in_place_detached(
                &self,
                nonce: &[u8; NONCE_LEN],
                aad: &[u8],
                buffer: &mut [u8],
                tag: &[u8; TAG_LEN],
            ) -> Result<(), Error> {
                let checked = check(aad.len(), Self::A_MAX, buffer.len(), Self::P_MAX);
                let opened = checked
                    .and_then(|()| authenticate(&self.0.run(nonce, aad, buffer, Some(tag)), tag));
                cleared_on_failure(buffer, opened)
            }
        }

        /// Shows no part of the key.
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($name), " { .. }"))
            }
        }
    };
}

/// AES-256 in Galois/Counter Mode, NIST SP 800-38D, with a nonce of 96 bits and a
/// tag of 128 bits.
///
/// Never use one nonce twice with a key. Two messages under one nonce show the
/// difference of their texts, and an opponent who has both can forge tags.
///
/// ```
/// use thin_rust_aes::{Aes256Gcm, Error};
///
/// // The caller takes the key from a source of secret random bytes and never
/// // repeats a nonce under it.
/// let cipher = Aes256Gcm::new(&[7; 32]);
/// let nonce = [1; 12];
///
/// let mut text = *b"pay 5 to Ada";
/// let tag = cipher.encrypt_in_place_detached(&nonce, b"order 17", &mut text)?;
/// assert_ne!(text, *b"pay 5 to Ada");
/// cipher.decrypt_in_place_detached(&nonce, b"order 17", &mut text, &tag)?;
/// assert_eq!(text, *b"pay 5 to Ada");
///
/// let refused = cipher.decrypt_in_place_detached(&nonce, b"order 18", &mut text, &tag);
/// assert_eq!((refused, text), (Err(Error::Authentication), [0; 12]));
/// # Ok::<(), Error>(())
/// ```
pub struct Aes256Gcm(Gcm);

// Section 5.2.1.1: at most 2³⁹ − 256 bits of text and 2⁶⁴ − 1 bits of data.
aead!(Aes256Gcm, Gcm, (1 << 36) - 32, (1 << 61) - 1);

impl Aes256Gcm {
    /// Encrypts a single message in place and returns its detached tag.
    /// Supply a fresh key for each message. For repeated use of a key
    /// with distinct nonces, prefer [`Self::new`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Length`] without writing if the message exceeds
    /// [`Self::P_MAX`] or the associated data exceed [`Self::A_MAX`].
    pub fn encrypt_once_detached(
        key: &[u8; KEY_LEN],
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        buffer: &mut [u8],
    ) -> Result<[u8; TAG_LEN], Error> {
        check(aad.len(), Self::A_MAX, buffer.len(), Self::P_MAX)?;
        Ok(crate::kernel::gcm_once(key, nonce, aad, buffer, None))
    }

    /// Opens a single message in place with a detached tag.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Length`] if the message exceeds [`Self::P_MAX`] or
    /// the associated data exceed [`Self::A_MAX`], and [`Error::Authentication`]
    /// on a tag mismatch. Both failures clear the entire buffer.
    pub fn decrypt_once_detached(
        key: &[u8; KEY_LEN],
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        buffer: &mut [u8],
        tag: &[u8; TAG_LEN],
    ) -> Result<(), Error> {
        let checked = check(aad.len(), Self::A_MAX, buffer.len(), Self::P_MAX);
        let opened = checked.and_then(|()| {
            let expected = crate::kernel::gcm_once(key, nonce, aad, buffer, Some(tag));
            authenticate(&expected, tag)
        });
        cleared_on_failure(buffer, opened)
    }
}

/// AES-256 in GCM-SIV, RFC 8452, with a nonce of 96 bits and a tag of 128 bits.
///
/// Two messages under one nonce show whether they are equal and nothing else about
/// their texts. Sealing passes over the text twice, and every message expands a key
/// of its own.
///
/// ```
/// use thin_rust_aes::{Aes256GcmSiv, Error};
///
/// let cipher = Aes256GcmSiv::new(&[7; 32]);
/// let mut text = *b"pay 5 to Ada";
/// let tag = cipher.encrypt_in_place_detached(&[1; 12], b"", &mut text)?;
/// cipher.decrypt_in_place_detached(&[1; 12], b"", &mut text, &tag)?;
/// assert_eq!(text, *b"pay 5 to Ada");
/// # Ok::<(), Error>(())
/// ```
pub struct Aes256GcmSiv(Siv);

// Section 6: P_MAX and A_MAX are 2³⁶ bytes.
aead!(Aes256GcmSiv, Siv, 1 << 36, 1 << 36);

#[cfg(test)]
mod tests {
    use super::{Aes256Gcm, Aes256GcmSiv, check, limit};
    use crate::Error;

    /// The limits are those of the specifications, and one byte more is refused.
    #[test]
    fn lengths_beyond_the_limits_are_refused() {
        assert_eq!(Aes256Gcm::P_MAX, limit(68_719_476_704));
        assert_eq!(Aes256Gcm::A_MAX, limit(2_305_843_009_213_693_951));
        assert_eq!(Aes256GcmSiv::P_MAX, limit(68_719_476_736));
        assert_eq!(Aes256GcmSiv::A_MAX, limit(68_719_476_736));
        for (a_max, p_max) in [
            (Aes256Gcm::A_MAX, Aes256Gcm::P_MAX),
            (Aes256GcmSiv::A_MAX, Aes256GcmSiv::P_MAX),
        ] {
            assert_eq!(check(a_max, a_max, p_max, p_max), Ok(()));
            #[cfg(target_pointer_width = "64")]
            {
                assert_eq!(check(a_max + 1, a_max, 0, p_max), Err(Error::Length));
                assert_eq!(check(0, a_max, p_max + 1, p_max), Err(Error::Length));
            }
        }
    }
}
