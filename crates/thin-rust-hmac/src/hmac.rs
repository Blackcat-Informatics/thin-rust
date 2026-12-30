// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! HMAC with SHA-256, FIPS 198-1.

use core::fmt;

use thin_rust_sha2::{Digest as _, Sha256};

use crate::TAG_LEN;
use crate::secret::{COVERED, CoverOnDrop, Secret};

/// The two states of SHA-256 behind the padded key. Its methods leave copies on the
/// stack, so they run inside [`covered`](thin_rust_stack::covered) alone.
pub(crate) struct Keyed {
    inner: Secret<Sha256>,
    outer: Secret<Sha256>,
}

impl Keyed {
    /// Two new states of SHA-256, which hold nothing secret and may be moved.
    pub(crate) fn unkeyed() -> Self {
        Self {
            inner: Secret(Sha256::new()),
            outer: Secret(Sha256::new()),
        }
    }

    /// Takes the key into unkeyed states where they lie.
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

    #[inline]
    pub(crate) fn copy(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            outer: self.outer.clone(),
        }
    }

    /// Takes the next bytes of the message into the inner state.
    pub(crate) fn absorb(&mut self, data: &[u8]) {
        self.inner.0.update(data);
    }

    /// Steps 6, 8 and 9 of Table 1. Leaves both states without the key.
    pub(crate) fn finish_into(&mut self, code: &mut [u8; TAG_LEN]) {
        let mut digest = Secret([0; TAG_LEN]);
        self.inner.0.finalize_reset(&mut digest.0);
        self.outer.0.update(&digest.0);
        self.outer.0.finalize_reset(code);
    }
}

/// HMAC-SHA-256 of messages that arrive in parts, one after the other under one key.
///
/// [`new`](Self::new) takes a key of any length, [`update`](Self::update) the next
/// bytes of the message, and [`finalize_reset`](Self::finalize_reset) gives the 32 bytes
/// of the code and makes the value ready for the next message. However a message is split,
/// the result is that of [`hmac`] for the whole. The parts are joined without a mark
/// between them, so a caller that authenticates several fields of variable length encodes
/// their lengths as well.
///
/// The value takes in the key once and keeps the states of SHA-256 behind it, which saves
/// two compressions for each further message. A clone goes on from the same place in the
/// message, for messages that begin alike or are made at the same time.
///
/// `new`, `update`, `finalize_reset`, `clone` and `clone_from` each overwrite the stack
/// that they used, which adds a fixed cost to each call. Pass a message in long parts
/// rather than byte by byte.
///
/// The specification defines the function for a message shorter than 2⁶¹ − 64 bytes.
/// Past that length the count of SHA-256 wraps. No method allocates or panics.
///
/// ```
/// use thin_rust_hmac::{Hmac, hmac};
///
/// let mut code = Hmac::new(b"key");
/// code.update(b"in two ");
/// code.update(b"parts");
/// assert_eq!(code.finalize_reset(), hmac(b"key", b"in two parts"));
///
/// code.update(b"the next message");
/// assert_eq!(code.finalize_reset(), hmac(b"key", b"the next message"));
/// ```
///
/// # Where to keep the value
///
/// The value is worth as much as the key: who reads its states can authenticate any
/// message. They are overwritten where the value lies when it is dropped. A move copies
/// the value, and nothing overwrites the place that it was moved from. Bind the result of
/// `new` or `clone` directly, use it by reference and let it drop where it is:
///
/// ```
/// # use thin_rust_hmac::Hmac;
/// fn code_of(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
///     let mut state = Hmac::new(key);
///     for part in parts {
///         state.update(part);
///     }
///     state.finalize_reset()
/// }
/// # assert_eq!(code_of(b"key", &[b"a", b"b"]), thin_rust_hmac::hmac(b"key", b"ab"));
/// ```
///
/// Each of these is a move and can leave the states behind: `Box::new(Hmac::new(key))`,
/// `Some(Hmac::new(key))`, an array of values, `drop(value)` and the assignment
/// `a = b.clone()`. Use [`a.clone_from(&b)`](Clone::clone_from) in place of the last.
pub struct Hmac {
    keyed: Keyed,
    /// The inner state with the message so far.
    message: Secret<Sha256>,
}

impl Clone for Hmac {
    /// A second value under the same key, at the same place in the message.
    ///
    /// Bind the result directly. Placing it by a move, as `a = b.clone()` or
    /// `Some(b.clone())` does, can leave its states where it was. The documentation of
    /// [`Hmac`] names the usual cases.
    fn clone(&self) -> Self {
        /// Keeps the parts of the new value in a frame that is covered.
        #[inline(never)]
        fn below(state: &Hmac) -> Hmac {
            Hmac {
                keyed: state.keyed.copy(),
                message: state.message.clone(),
            }
        }
        let _cover = CoverOnDrop;
        below(self)
    }

    /// Makes this value a clone of `source` where it lies, without a move of either.
    fn clone_from(&mut self, source: &Self) {
        thin_rust_stack::covered::<COVERED>(|| {
            self.keyed.inner.0 = source.keyed.inner.0.clone();
            self.keyed.outer.0 = source.keyed.outer.0.clone();
            self.message.0 = source.message.0.clone();
        });
    }
}

impl Hmac {
    /// A state for messages under `key`, which may have any length, zero included.
    ///
    /// A key longer than 64 bytes, the block of SHA-256, is replaced by its digest, as
    /// FIPS 198-1 states. A shorter one is padded with zeros, so a key and the same
    /// key with zeros behind it, up to 64 bytes, give equal codes.
    ///
    /// Bind the result directly. Placing it by a move, as `Box::new(Hmac::new(key))` or
    /// `Some(Hmac::new(key))` does, can leave its states where it was. The documentation
    /// of [`Hmac`] names the usual cases.
    #[must_use]
    #[expect(
        clippy::redundant_clone,
        reason = "the clone is returned so that the original is overwritten in place"
    )]
    pub fn new(key: &[u8]) -> Self {
        let mut state = Self {
            keyed: Keyed::unkeyed(),
            message: Secret(Sha256::new()),
        };
        thin_rust_stack::covered::<COVERED>(|| {
            state.keyed.take_key(key);
            state.message.0 = state.keyed.inner.0.clone();
        });
        // A return of `state` itself would leave it here. The clone is written to the
        // place of the returned value, and then `state` is overwritten.
        state.clone()
    }

    /// Takes the next bytes of the message.
    pub fn update(&mut self, data: &[u8]) {
        thin_rust_stack::covered::<COVERED>(|| self.message.0.update(data));
    }

    /// The code of the whole message. The value is then as [`new`](Self::new) made it:
    /// under the same key, with no part of a message.
    ///
    /// Do not compare a received code with it by `==`, which may stop at the first
    /// difference and so show its place in the time. Join the exclusive-or of every pair
    /// of bytes with `|`, pass the result through [`core::hint::black_box`] and compare
    /// it with zero once. The README shows this.
    #[must_use]
    pub fn finalize_reset(&mut self) -> [u8; TAG_LEN] {
        let mut code = [0; TAG_LEN];
        thin_rust_stack::covered::<COVERED>(|| {
            // Steps 6, 8 and 9 of Table 1. The state of the message serves for both hashes.
            let mut digest = Secret([0; TAG_LEN]);
            self.message.0.finalize_reset(&mut digest.0);
            self.message.0 = self.keyed.outer.0.clone();
            self.message.0.update(&digest.0);
            self.message.0.finalize_reset(&mut code);
            self.message.0 = self.keyed.inner.0.clone();
        });
        code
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
    thin_rust_stack::covered::<COVERED>(|| {
        let mut state = Keyed::unkeyed();
        state.take_key(key);
        state.absorb(message);
        state.finish_into(&mut code);
    });
    code
}
