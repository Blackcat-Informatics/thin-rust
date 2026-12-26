// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The permutation Keccak-f\[1600\] (FIPS 202 §3). The round constants, the
//! rotation offsets and the lane permutation are computed at compile time from
//! the algorithms of the specification.

use thin_rust_block::SecretArray;

/// The number of 64-bit lanes in the 1600-bit state.
pub(crate) const LANES: usize = 25;
/// Keccak-f\[1600\] has `12 + 2·l` rounds with `l = log2(64) = 6`.
const ROUNDS: usize = 24;

/// FIPS 202 Algorithm 5, `rc(t)`: the output bit of an 8-bit linear feedback
/// shift register. Bit `i` of `r` holds `R[i]`.
const fn rc(t: usize) -> bool {
    let steps = t % 255;
    if steps == 0 {
        return true;
    }
    let mut r: u16 = 0b0000_0001; // R = 10000000
    let mut i = 1;
    while i <= steps {
        r <<= 1; // R = 0 || R
        let r8 = (r >> 8) & 1;
        r ^= r8 | (r8 << 4) | (r8 << 5) | (r8 << 6); // R[0], R[4], R[5], R[6] ^= R[8]
        r &= 0xff; // Trunc8
        i += 1;
    }
    r & 1 == 1
}

/// FIPS 202 Algorithm 6, steps 2–3: `RC[2^j − 1] = rc(j + 7·ir)` for
/// `j = 0..=6`, for every round index `ir`.
const fn round_constants() -> [u64; ROUNDS] {
    let mut constants = [0u64; ROUNDS];
    let mut ir = 0;
    while ir < ROUNDS {
        let mut j = 0;
        while j <= 6 {
            if rc(j + 7 * ir) {
                constants[ir] |= 1 << ((1 << j) - 1);
            }
            j += 1;
        }
        ir += 1;
    }
    constants
}

/// FIPS 202 Algorithm 2: the ρ rotation of lane `x + 5y`, walking
/// `(x, y) → (y, (2x + 3y) mod 5)` from `(1, 0)` for `t = 0..24`.
const fn rotation_offsets() -> [u32; LANES] {
    let mut offsets = [0u32; LANES];
    let (mut x, mut y) = (1, 0);
    let mut t: u32 = 0;
    while t < 24 {
        offsets[x + 5 * y] = ((t + 1) * (t + 2) / 2) % 64;
        (x, y) = (y, (2 * x + 3 * y) % 5);
        t += 1;
    }
    offsets
}

/// FIPS 202 Algorithm 3, `A'[x, y] = A[(x + 3y) mod 5, x]`: the source lane
/// of each destination lane `x + 5y`.
const fn permutation_sources() -> [usize; LANES] {
    let mut sources = [0usize; LANES];
    let mut y = 0;
    while y < 5 {
        let mut x = 0;
        while x < 5 {
            sources[x + 5 * y] = (x + 3 * y) % 5 + 5 * x;
            x += 1;
        }
        y += 1;
    }
    sources
}

const ROUND_CONSTANTS: [u64; ROUNDS] = round_constants();
const RHO: [u32; LANES] = rotation_offsets();
const PI_SOURCE: [usize; LANES] = permutation_sources();

/// One round, `ι(χ(π(ρ(θ(A)))), ir)` (FIPS 202 §3.3), with ρ and π fused:
/// each destination lane takes its π source lane, θ-adjusted and ρ-rotated.
macro_rules! round {
    ($state:expr, $constant:expr, $scratch:expr) => {{
        let a = &mut *$state;
        let round_constant = $constant;
        // θ: column parities, then each lane absorbs two neighbouring columns.
        let (c, rest) = $scratch.split_at_mut(5);
        let (d, b) = rest.split_at_mut(5);
        for x in 0..5 {
            c[x] = a[x] ^ a[x + 5] ^ a[x + 10] ^ a[x + 15] ^ a[x + 20];
        }
        for x in 0..5 {
            d[x] = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
        }
        // ρ and π use compile-time lane indices and rotations. LLVM otherwise
        // retains indexed loads and variable shifts on baseline targets.
        macro_rules! rho_pi {
            ($dest:literal) => {{
                const SOURCE: usize = PI_SOURCE[$dest];
                b[$dest] = (a[SOURCE] ^ d[SOURCE % 5]).rotate_left(RHO[SOURCE]);
            }};
        }
        rho_pi!(0);
        rho_pi!(1);
        rho_pi!(2);
        rho_pi!(3);
        rho_pi!(4);
        rho_pi!(5);
        rho_pi!(6);
        rho_pi!(7);
        rho_pi!(8);
        rho_pi!(9);
        rho_pi!(10);
        rho_pi!(11);
        rho_pi!(12);
        rho_pi!(13);
        rho_pi!(14);
        rho_pi!(15);
        rho_pi!(16);
        rho_pi!(17);
        rho_pi!(18);
        rho_pi!(19);
        rho_pi!(20);
        rho_pi!(21);
        rho_pi!(22);
        rho_pi!(23);
        rho_pi!(24);
        // χ, row by row.
        for y in 0..5 {
            let row = 5 * y;
            for x in 0..5 {
                a[row + x] = b[row + x] ^ (!b[row + (x + 1) % 5] & b[row + (x + 2) % 5]);
            }
        }
        // ι.
        a[0] ^= round_constant;
    }};
}

/// Keccak-f\[1600\] (FIPS 202 Algorithm 7 with `nr = 24`) over a state whose
/// lane `(x, y)` is `state[x + 5y]`, each lane holding bits `z = 0..64` from
/// least to most significant.
pub(crate) fn keccak_f1600(state: &mut [u64; LANES]) {
    let mut scratch = SecretArray::from_array([0u64; 10 + LANES]);
    permute(state, &mut scratch);
}

fn permute(state: &mut [u64; LANES], scratch: &mut SecretArray<u64, { 10 + LANES }>) {
    // One workspace lives for the complete permutation. Every c/d/b slot is
    // overwritten before it is read in each round. Clear it at its last use.
    // Two rounds expose scheduling freedom without expanding all 24 rounds.
    for constants in ROUND_CONSTANTS.as_chunks::<2>().0 {
        round!(state, constants[0], scratch);
        round!(state, constants[1], scratch);
    }
    scratch.clear();
}

#[cfg(test)]
mod tests {
    use super::{LANES, SecretArray, permute};

    #[test]
    fn a_permutation_clears_its_whole_workspace() {
        let mut scratch = SecretArray::from_array([u64::MAX; 10 + LANES]);
        let mut state = [0; LANES];
        for _ in 0..2 {
            permute(&mut state, &mut scratch);
            assert_eq!(*scratch, [0; 10 + LANES]);
            assert!(state.iter().any(|&lane| lane != 0));
            scratch.fill(u64::MAX);
        }
    }
}
