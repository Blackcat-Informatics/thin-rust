// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! PBKDF2 with HMAC-SHA-256, RFC 8018, section 5.2.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

use crate::TAG_LEN;
use crate::hmac::Keyed;
use crate::secret::{COVERED, Secret};

/// The longest output of [`pbkdf2`] in bytes: 2³² − 1 blocks of 32 bytes, the limit of
/// RFC 8018. No slice on a target with 32-bit addresses is longer.
pub const PBKDF2_MAX_OUTPUT_LEN: u64 = (u32::MAX as u64) * (TAG_LEN as u64);

/// Why [`pbkdf2`] derived nothing.
///
/// Structured inspection reports the codes `pbkdf2-zero-iterations`, without a field,
/// and `pbkdf2-output-too-long` with the unsigned fields `length` and `limit`, both in
/// bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pbkdf2Error {
    /// The iteration count is zero. RFC 8018 defines the function from one on.
    ZeroIterations,
    /// The output is longer than [`PBKDF2_MAX_OUTPUT_LEN`].
    OutputTooLong {
        /// The length of the output that the caller passed, in bytes.
        length: usize,
    },
}

impl Display for Pbkdf2Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroIterations => f.write_str("the iteration count is zero"),
            Self::OutputTooLong { length } => write!(
                f,
                "the output of {length} bytes is longer than the limit of {PBKDF2_MAX_OUTPUT_LEN}"
            ),
        }
    }
}

impl core::error::Error for Pbkdf2Error {}

impl StructuredError for Pbkdf2Error {
    thin_rust_error::error_visit! {
        ZeroIterations => "pbkdf2-zero-iterations" {},
        OutputTooLong { length } => "pbkdf2-output-too-long" {
            "length" => Unsigned(*length as u128),
            "limit" => Unsigned(u128::from(PBKDF2_MAX_OUTPUT_LEN)),
        },
    }
}

fn check(iterations: u32, length: usize) -> Result<(), Pbkdf2Error> {
    if iterations == 0 {
        return Err(Pbkdf2Error::ZeroIterations);
    }
    if u64::try_from(length).map_or(true, |length| length > PBKDF2_MAX_OUTPUT_LEN) {
        return Err(Pbkdf2Error::OutputTooLong { length });
    }
    Ok(())
}

/// Derives a key from a password: fills `out` with PBKDF2-HMAC-SHA-256 of RFC 8018,
/// section 5.2.
///
/// The password and the salt may have any length. `iterations` is the caller's choice
/// and sets the price of one guess, for the caller and for an opponent alike. The
/// call makes `iterations` steps for each 32 bytes of `out` or part of them, each of
/// two compressions of SHA-256, on one thread. An opponent needs only the blocks that
/// tell a right guess from a wrong one, so an output beyond 32 bytes costs the caller
/// more than the opponent.
///
/// A shorter output is the beginning of a longer one. An empty `out` stays empty and
/// is no error. The call does not allocate or panic. It overwrites its working state and
/// the stack that it used before it returns. The crate documentation gives the limits of
/// that.
///
/// ```
/// use thin_rust_hmac::{Pbkdf2Error, pbkdf2};
///
/// // The first bytes of the first example in RFC 7914, section 11.
/// let mut key = [0; 4];
/// pbkdf2(b"passwd", b"salt", 1, &mut key)?;
/// assert_eq!(key, [0x55, 0xac, 0x04, 0x6e]);
///
/// let refused = pbkdf2(b"passwd", b"salt", 0, &mut key);
/// assert_eq!(refused, Err(Pbkdf2Error::ZeroIterations));
/// # Ok::<(), Pbkdf2Error>(())
/// ```
///
/// # Errors
///
/// [`Pbkdf2Error::ZeroIterations`] where `iterations` is zero, whatever the length of
/// `out`, and [`Pbkdf2Error::OutputTooLong`] where `out` is longer than
/// [`PBKDF2_MAX_OUTPUT_LEN`]. `out` is then unchanged.
pub fn pbkdf2(
    password: &[u8],
    salt: &[u8],
    iterations: u32,
    out: &mut [u8],
) -> Result<(), Pbkdf2Error> {
    check(iterations, out.len())?;
    thin_rust_stack::covered::<COVERED>(|| derive(password, salt, iterations, out));
    Ok(())
}

/// Steps 2 to 4 of RFC 8018, section 5.2, for arguments within its limits.
fn derive(password: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
    let mut keyed = Keyed::unkeyed();
    keyed.take_key(password);
    let mut salted = keyed.copy();
    salted.absorb(salt);
    // The inclusive range ends at the last block that the limit allows.
    for (index, block) in (1..=u32::MAX).zip(out.chunks_mut(TAG_LEN)) {
        let mut state = salted.copy();
        state.absorb(&index.to_be_bytes());
        let mut last = Secret([0; TAG_LEN]);
        state.finish_into(&mut last.0);
        let mut sum = last.clone();
        for _ in 1..iterations {
            let mut state = keyed.copy();
            state.absorb(&last.0);
            state.finish_into(&mut last.0);
            for (sum, last) in sum.0.iter_mut().zip(&last.0) {
                *sum ^= last;
            }
        }
        block.copy_from_slice(&sum.0[..block.len()]);
    }
}

#[cfg(test)]
mod tests {
    use super::{Pbkdf2Error, check};

    /// The limit is 2³² − 1 blocks, and one byte more is refused with its length.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn an_output_beyond_the_limit_is_refused() {
        let limit = 137_438_953_440;
        assert_eq!(check(1, limit), Ok(()));
        let length = limit + 1;
        assert_eq!(check(1, length), Err(Pbkdf2Error::OutputTooLong { length }));
        assert_eq!(check(0, length), Err(Pbkdf2Error::ZeroIterations));
    }
}
