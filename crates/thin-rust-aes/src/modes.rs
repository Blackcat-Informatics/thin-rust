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

/// `crypt` hashes nothing.
pub(crate) const NOTHING: u8 = 0;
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

        /// The state of one GCM-SIV key.
        pub(crate) struct SivKey(Schedule);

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

        $(#[$feature])*
        pub(crate) fn siv_new(key: &[u8; 32]) -> SivKey {
            SivKey(expand(key))
        }

        /// The keys of one nonce, RFC 8452, section 4.
        $(#[$feature])*
        fn siv_derive(key: &SivKey, nonce: u128, blocks: usize) -> (Schedule, Powers) {
            let nonce = nonce << 32;
            let counters = core::array::from_fn::<_, 6, _>(|i| nonce | i as u128);
            let parts = thin_rust_block::SecretArray::from_array(encrypt(&key.0, counters));
            let mut bytes = thin_rust_block::SecretBytes::<32>::new();
            for (to, part) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(&parts[2..]) {
                to.copy_from_slice(&part.to_le_bytes()[..8]);
            }
            let low = u128::from(u64::MAX);
            let hash_key = parts[0] & low | parts[1] << 64;
            (expand(&bytes), prepare(hash_key, blocks))
        }

        /// The tag from the hash of the data and the text, RFC 8452, section 4.
        $(#[$feature])*
        fn siv_tag(
            schedule: &Schedule,
            powers: &Powers,
            nonce: u128,
            hash: u128,
            lengths: u128,
        ) -> u128 {
            let hash = absorb::<true>(powers, hash, &lengths.to_le_bytes());
            let [tag] = encrypt(schedule, [(hash ^ nonce) & (u128::MAX >> 1)]);
            tag
        }

        /// Encrypts the buffer, or decrypts it with the tag that came with it, and
        /// gives the tag of the data and the plaintext.
        $(#[$feature])*
        pub(crate) fn siv(
            key: &SivKey,
            nonce: &[u8; 12],
            aad: &[u8],
            buffer: &mut [u8],
            received: Option<&[u8; 16]>,
        ) -> [u8; 16] {
            let mut first = [0; 16];
            first[..12].copy_from_slice(nonce);
            let nonce = u128::from_le_bytes(first);
            let blocks = aad.len().max(buffer.len()).div_ceil(16);
            let (schedule, powers) = &siv_derive(key, nonce, blocks);
            let lengths = $crate::modes::bits(buffer) << 64 | $crate::modes::bits(aad);
            let hash = absorb::<true>(powers, 0, aad);
            let top = 1 << 127;
            let tag = if let Some(received) = received {
                let counter = u128::from_le_bytes(*received) | top;
                let hash = crypt::<true, { $crate::modes::OUTPUT }>(
                    schedule, powers, hash, counter, buffer,
                );
                siv_tag(schedule, powers, nonce, hash, lengths)
            } else {
                let hash = absorb::<true>(powers, hash, buffer);
                let tag = siv_tag(schedule, powers, nonce, hash, lengths);
                crypt::<true, { $crate::modes::NOTHING }>(
                    schedule, powers, hash, tag | top, buffer,
                );
                tag
            };
            tag.to_le_bytes()
        }
    };
}
pub(crate) use modes;
