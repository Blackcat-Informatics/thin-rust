// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The input of the tests and a second computation of the checksum.

/// `len` bytes of a 64-bit linear congruential generator: the state starts at
/// `0x2545F4914F6CDD1D`, each step multiplies it by `0x5851F42D4C957F2D` and
/// adds 1, and the byte is the top one.
pub(crate) fn sample(len: usize) -> Vec<u8> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    (0..len)
        .map(|_| {
            state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
            state.to_be_bytes()[0]
        })
        .collect()
}

/// The definition, one bit at a time: division by the reflected polynomial
/// from a register of ones, complemented.
pub(crate) fn by_definition(data: &[u8]) -> u32 {
    !data.iter().fold(u32::MAX, |register, &byte| {
        (0..8).fold(register ^ u32::from(byte), |r, _| {
            (r >> 1) ^ (0xEDB8_8320 & (r & 1).wrapping_neg())
        })
    })
}
