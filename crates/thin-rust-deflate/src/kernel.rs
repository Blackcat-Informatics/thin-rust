// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Select the instruction set for one run of DEFLATE symbols.

use crate::{ErrorKind, Inflater};

#[inline]
pub(crate) fn symbols(
    decoder: &mut Inflater,
    input: &[u8],
    pos: &mut usize,
) -> Result<(), ErrorKind> {
    #[cfg(all(target_arch = "x86_64", target_endian = "little"))]
    if bmi2_available() {
        // SAFETY: the target or the runtime feature check guarantees BMI2.
        return unsafe { bmi2_symbols(decoder, input, pos) };
    }
    decoder.fast_symbols(input, pos)
}

#[cfg(all(target_arch = "x86_64", target_endian = "little"))]
fn bmi2_available() -> bool {
    #[cfg(feature = "std")]
    {
        std::is_x86_feature_detected!("bmi2")
    }
    #[cfg(not(feature = "std"))]
    {
        cfg!(target_feature = "bmi2")
    }
}

#[cfg(all(target_arch = "x86_64", target_endian = "little"))]
#[target_feature(enable = "bmi2")]
fn bmi2_symbols(decoder: &mut Inflater, input: &[u8], pos: &mut usize) -> Result<(), ErrorKind> {
    decoder.fast_symbols(input, pos)
}
