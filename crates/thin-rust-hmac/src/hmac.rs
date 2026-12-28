// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! HMAC with SHA-256, FIPS 198-1.

use core::fmt;

use thin_rust_sha2::{Digest as _, Sha256};

use crate::TAG_LEN;
use crate::secret::{CoverOnDrop, Secret, covered};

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
/// two compressions that take in the key. The states are worth as much as the key: who
/// reads them can authenticate any message. They are overwritten where the value lies
/// when it is finalized or dropped. A move of the value by the caller, among them the
/// call of `finalize`, can leave a whole copy of both where it was. [`hmac`] leaves none.
///
/// `new`, `update`, `finalize` and `clone` each overwrite the stack that they used, which
/// adds a fixed cost to each call. Pass a message in long parts rather than byte by byte.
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
pub struct Hmac {
    inner: Secret<Sha256>,
    outer: Secret<Sha256>,
}

impl Clone for Hmac {
    fn clone(&self) -> Self {
        /// Keeps the parts of the new value in a frame that is covered.
        #[inline(never)]
        fn below(state: &Hmac) -> Hmac {
            state.copy()
        }
        let _cover = CoverOnDrop;
        below(self)
    }
}

impl Hmac {
    /// A state for a message under `key`, which may have any length, zero included.
    ///
    /// A key longer than 64 bytes, the block of SHA-256, is replaced by its digest, as
    /// FIPS 198-1 states. A shorter one is padded with zeros, so a key and the same
    /// key with zeros behind it, up to 64 bytes, give equal codes.
    #[must_use]
    #[expect(
        clippy::redundant_clone,
        reason = "the clone is returned so that the original is overwritten in place"
    )]
    pub fn new(key: &[u8]) -> Self {
        let mut state = Self::unkeyed();
        covered(|| state.take_key(key));
        // A return of `state` itself would leave it here. The clone is written to the
        // place of the returned value, and then `state` is overwritten.
        state.clone()
    }

    /// [`clone`](Self::clone) for a caller that covers the stack itself.
    #[inline]
    pub(crate) fn copy(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            outer: self.outer.clone(),
        }
    }

    /// Two new states of SHA-256, which hold nothing secret and may be moved.
    pub(crate) fn unkeyed() -> Self {
        Self {
            inner: Secret(Sha256::new()),
            outer: Secret(Sha256::new()),
        }
    }

    /// Takes the key into unkeyed states where they lie. No keyed state is moved, since
    /// a move leaves a copy that nothing overwrites.
    pub(crate) fn take_key(&mut self, key: &[u8]) {
        // Table 1 of FIPS 198-1: steps 1 to 3 give K0, steps 4 and 7 the two pads.
        let mut block = Secret([0; Sha256::BLOCK_LEN]);
        if key.len() > block.0.len() {
            self.inner.0.update(key);
            self.inner.0.finalize_reset(&mut block.0);
        } else {
            block.0[..key.len()].copy_from_slice(key);
        }
        for (state, change) in [(&mut self.inner, 0x36), (&mut self.outer, 0x36 ^ 0x5c)] {
            for byte in &mut block.0 {
                *byte ^= change;
            }
            state.0.update(&block.0);
        }
    }

    /// Takes the next bytes of the message.
    pub fn update(&mut self, data: &[u8]) {
        covered(|| self.absorb(data));
    }

    /// [`update`](Self::update) for a caller that covers the stack itself.
    pub(crate) fn absorb(&mut self, data: &[u8]) {
        self.inner.0.update(data);
    }

    /// The code of the whole message. The states are overwritten where this call holds
    /// them, and not in the place that the value was moved from.
    ///
    /// Do not compare a received code with it by `==`, which may stop at the first
    /// difference and so show its place in the time. Join the exclusive-or of every pair
    /// of bytes with `|`, pass the result through [`core::hint::black_box`] and compare
    /// it with zero once. The README shows this.
    #[must_use]
    pub fn finalize(mut self) -> [u8; TAG_LEN] {
        let mut code = [0; TAG_LEN];
        covered(|| self.finish_into(&mut code));
        code
    }

    /// Steps 6, 8 and 9 of Table 1. Leaves both states without the key.
    pub(crate) fn finish_into(&mut self, code: &mut [u8; TAG_LEN]) {
        let mut digest = Secret([0; TAG_LEN]);
        self.inner.0.finalize_reset(&mut digest.0);
        self.outer.0.update(&digest.0);
        self.outer.0.finalize_reset(code);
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
/// messages under one key. The call does not allocate or panic. It overwrites its working
/// state and the stack that it used before it returns. The crate documentation gives the
/// limits of that.
///
/// ```
/// // Test case 2 of RFC 4231.
/// let code = thin_rust_hmac::hmac(b"Jefe", b"what do ya want for nothing?");
/// assert_eq!(code[..4], [0x5b, 0xdc, 0xc1, 0x46]);
/// ```
#[must_use]
pub fn hmac(key: &[u8], message: &[u8]) -> [u8; TAG_LEN] {
    let mut code = [0; TAG_LEN];
    covered(|| {
        let mut state = Hmac::unkeyed();
        state.take_key(key);
        state.absorb(message);
        state.finish_into(&mut code);
    });
    code
}
