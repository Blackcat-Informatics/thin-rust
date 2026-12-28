// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! HMAC with SHA-256, FIPS 198-1.

use core::fmt;

use thin_rust_sha2::Sha256;

use crate::TAG_LEN;
use crate::secret::Secret;

/// HMAC-SHA-256 of a message that arrives in parts.
///
/// [`new`](Self::new) takes a key of any length, [`update`](Self::update) the next
/// bytes of the message, and [`finalize`](Self::finalize) gives the 32 bytes of the
/// code. However the message is split, the result is that of [`hmac`] for the whole.
/// The parts are joined without a mark between them, so a caller that authenticates
/// several fields of variable length encodes their lengths as well.
///
/// The value holds the two states of SHA-256 behind the padded key. A clone made
/// before the first `update` serves the next message under the same key and saves the
/// two compressions that take in the key. Both states are overwritten on drop. They
/// are worth as much as the key: who reads them can authenticate any message.
///
/// The specification defines the function for a message shorter than 2⁶¹ − 64 bytes.
/// Past that length the count of SHA-256 wraps. No method allocates or panics.
///
/// ```
/// use thin_rust_hmac::{Hmac, hmac};
///
/// let keyed = Hmac::new(b"key");
/// let mut code = keyed.clone();
/// code.update(b"in two ");
/// code.update(b"parts");
/// assert_eq!(code.finalize(), hmac(b"key", b"in two parts"));
///
/// let mut code = keyed;
/// code.update(b"the next message");
/// assert_eq!(code.finalize(), hmac(b"key", b"the next message"));
/// ```
#[derive(Clone)]
pub struct Hmac {
    inner: Secret<Sha256>,
    outer: Secret<Sha256>,
}

impl Hmac {
    /// A state for a message under `key`, which may have any length, zero included.
    ///
    /// A key longer than 64 bytes, the block of SHA-256, is replaced by its digest, as
    /// FIPS 198-1 states. A shorter one is padded with zeros, so a key and the same
    /// key with zeros behind it, up to 64 bytes, give equal codes.
    #[must_use]
    pub fn new(key: &[u8]) -> Self {
        // Table 1 of FIPS 198-1: steps 1 to 3 give K0, steps 4 and 7 the two pads.
        let mut block = Secret([0; Sha256::BLOCK_LEN]);
        if key.len() > block.0.len() {
            let mut hasher = Secret(Sha256::new());
            hasher.0.update(key);
            let digest = Secret(hasher.0.finalize_reset_array());
            block.0[..TAG_LEN].copy_from_slice(&digest.0);
        } else {
            block.0[..key.len()].copy_from_slice(key);
        }
        let mut keyed = |change: u8| {
            for byte in &mut block.0 {
                *byte ^= change;
            }
            let mut state = Secret(Sha256::new());
            state.0.update(&block.0);
            state
        };
        Self {
            inner: keyed(0x36),
            outer: keyed(0x36 ^ 0x5c),
        }
    }

    /// Takes the next bytes of the message.
    pub fn update(&mut self, data: &[u8]) {
        self.inner.0.update(data);
    }

    /// The code of the whole message. The working state is overwritten.
    ///
    /// Compare a received code with it in a time that does not depend on the place of
    /// the first difference. `==` on arrays does not promise that.
    #[must_use]
    pub fn finalize(mut self) -> [u8; TAG_LEN] {
        self.finish().0
    }

    /// Steps 6, 8 and 9 of Table 1. Leaves both states without the key.
    pub(crate) fn finish(&mut self) -> Secret<[u8; TAG_LEN]> {
        let digest = Secret(self.inner.0.finalize_reset_array());
        self.outer.0.update(&digest.0);
        Secret(self.outer.0.finalize_reset_array())
    }
}

/// Shows no part of the key or the message.
impl fmt::Debug for Hmac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Hmac { .. }")
    }
}

/// HMAC-SHA-256 of one message under a key of any length, FIPS 198-1.
///
/// The 32 bytes are the whole code. A format with a shorter one keeps the leading
/// bytes. [`Hmac`] states the limits, takes a message in parts and serves several
/// messages under one key. The call does not allocate or panic, and overwrites its
/// working state before it returns.
///
/// ```
/// // Test case 2 of RFC 4231.
/// let code = thin_rust_hmac::hmac(b"Jefe", b"what do ya want for nothing?");
/// assert_eq!(code[..4], [0x5b, 0xdc, 0xc1, 0x46]);
/// ```
#[must_use]
pub fn hmac(key: &[u8], message: &[u8]) -> [u8; TAG_LEN] {
    let mut state = Hmac::new(key);
    state.update(message);
    state.finalize()
}
