// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The candidates for the nonce of RFC 6979, section 3.2, with HMAC-SHA-256.
//!
//! The order of both curves and the digest of SHA-256 have 256 bits, so each
//! candidate is one output of HMAC.

use thin_rust_hmac::hmac;

/// `K` and `V` of the section. Both are secret, and the stack that holds them is
/// covered by the caller.
pub(crate) struct Candidates {
    k: [u8; 32],
    v: [u8; 32],
}

impl Candidates {
    /// Steps b to g, for `x`, the key as `int2octets` gives it, and `h`, the
    /// digest as `bits2octets` gives it.
    pub(crate) fn new(x: &[u8; 32], h: &[u8; 32]) -> Self {
        let mut state = Self {
            k: [0; 32],
            v: [1; 32],
        };
        let mut message = [0; 97];
        message[33..65].copy_from_slice(x);
        message[65..].copy_from_slice(h);
        for separator in [0, 1] {
            message[..32].copy_from_slice(&state.v);
            message[32] = separator;
            state.k = hmac(&state.k, &message);
            state.v = hmac(&state.k, &state.v);
        }
        state
    }

    /// Step h.2: the next candidate.
    pub(crate) fn take(&mut self) -> &[u8; 32] {
        self.v = hmac(&self.k, &self.v);
        &self.v
    }

    /// The end of step h.3, after a candidate that does not serve.
    pub(crate) fn refuse(&mut self) {
        let mut message = [0; 33];
        message[..32].copy_from_slice(&self.v);
        self.k = hmac(&self.k, &message);
        self.v = hmac(&self.k, &self.v);
    }
}
