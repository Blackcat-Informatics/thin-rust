// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! GCM (NIST SP 800-38D) and GCM-SIV (RFC 8452), written once for every form of
//! the cipher.
//!
//! [`modes!`] puts the functions into the module that calls it, with the attributes
//! that it is given, such as the processor features of a kernel. The module holds
//! these items:
//!
//! | Item | Meaning |
//! |---|---|
//! | `Schedule` | the expanded key |
//! | `Powers` | a hash key, prepared |
//! | `expand(key)` | the schedule of a key |
//! | `encrypt(schedule, blocks)` | the cipher on a few blocks |
//! | `prepare(key, blocks)` | the powers of a hash key for messages of up to so many blocks |
//! | `absorb::<SIV>(powers, hash, data)` | the hash after more data, with zeros up to a whole block |
//! | `crypt::<SIV, HASH>(schedule, powers, hash, counter, buffer)` | counter mode, and the hash after the text |
//!
//! A block is the little-endian number of its bytes, and a hash is an element of
//! the field of POLYVAL. `SIV` states how a block becomes an element and where its
//! counter stands: as it is and in the first four bytes, little-endian, for
//! GCM-SIV, and with reversed bytes and in the last four, big-endian, for GCM.

/// `crypt` hashes the text before it works on it.
pub(crate) const INPUT: u8 = 1;
/// `crypt` hashes the text that it leaves.
pub(crate) const OUTPUT: u8 = 2;

/// The element that a block stands for.
#[inline]
pub(crate) const fn element<const SIV: bool>(block: u128) -> u128 {
    if SIV { block } else { block.swap_bytes() }
}

/// The number of bits in `bytes`. The limits of both modes keep it below 2⁶⁴.
#[inline]
pub(crate) const fn bits(bytes: &[u8]) -> u128 {
    (bytes.len() as u128) << 3
}

macro_rules! modes {
    ($(#[$feature:meta])*) => {
        /// The state of one GCM key.
        pub(crate) struct GcmKey {
            schedule: Schedule,
            powers: Powers,
        }

        $(#[$feature])*
        pub(crate) fn gcm_new(key: &[u8; 32]) -> GcmKey {
            let schedule = expand(key);
            let [hash_key] = encrypt(&schedule, [0]);
            let powers = prepare($crate::field::ghash_key(hash_key.swap_bytes()), usize::MAX);
            GcmKey { schedule, powers }
        }

        /// Encrypts the buffer, or decrypts it where a tag came with it, and gives the
        /// tag of the ciphertext.
        $(#[$feature])*
        pub(crate) fn gcm(
            key: &GcmKey,
            nonce: &[u8; 12],
            aad: &[u8],
            buffer: &mut [u8],
            received: Option<&[u8; 16]>,
        ) -> [u8; 16] {
            let GcmKey { schedule, powers } = key;
            // The counter 1 serves the tag, and the text starts at 2.
            let mut first = [0; 16];
            first[..12].copy_from_slice(nonce);
            let nonce = u128::from_le_bytes(first);
            let [mask] = encrypt(schedule, [nonce | 1 << 120]);
            let lengths = $crate::modes::bits(aad) << 64 | $crate::modes::bits(buffer);
            let hash = absorb::<false>(powers, 0, aad);
            let counter = nonce | 2 << 120;
            let hash = if received.is_some() {
                crypt::<false, { $crate::modes::INPUT }>(schedule, powers, hash, counter, buffer)
            } else {
                crypt::<false, { $crate::modes::OUTPUT }>(schedule, powers, hash, counter, buffer)
            };
            let hash = absorb::<true>(powers, hash, &lengths.to_le_bytes());
            (hash.swap_bytes() ^ mask).to_le_bytes()
        }
    };
}
pub(crate) use modes;
