// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The constants of FIPS 180-4 and the rounds on the general registers.

/// FIPS 180-4 §5.3.1.
pub(crate) const INITIAL: [u32; 5] = [
    0x6745_2301,
    0xefcd_ab89,
    0x98ba_dcfe,
    0x1032_5476,
    0xc3d2_e1f0,
];

/// FIPS 180-4 §4.2.1: `K_t` for t in 0–19, 20–39, 40–59 and 60–79.
pub(crate) const K: [u32; 4] = [0x5a82_7999, 0x6ed9_eba1, 0x8f1b_bcdc, 0xca62_c1d6];

/// FIPS 180-4 §6.1.2 over every whole 64-byte block of `blocks`, with the
/// sixteen-word circular message schedule of §6.1.3.
#[expect(
    clippy::many_single_char_names,
    reason = "the working variables have the names of FIPS 180-4"
)]
pub(crate) fn compress(state: &mut [u32; 5], blocks: &[u8]) {
    for block in blocks.as_chunks::<64>().0 {
        let mut w = [0u32; 16];
        for (word, bytes) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        let [mut a, mut b, mut c, mut d, mut e] = *state;
        macro_rules! rounds {
            ($range:expr, $k:expr, |$x:ident, $y:ident, $z:ident| $f:expr) => {
                for t in $range {
                    if t >= 16 {
                        let s = t % 16;
                        w[s] = (w[(t - 3) % 16] ^ w[(t - 8) % 16] ^ w[(t - 14) % 16] ^ w[s])
                            .rotate_left(1);
                    }
                    let ($x, $y, $z) = (b, c, d);
                    let temp = a
                        .rotate_left(5)
                        .wrapping_add($f)
                        .wrapping_add(e)
                        .wrapping_add($k)
                        .wrapping_add(w[t % 16]);
                    e = d;
                    d = c;
                    c = b.rotate_left(30);
                    b = a;
                    a = temp;
                }
            };
        }
        rounds!(0..20, K[0], |x, y, z| (x & y) ^ (!x & z));
        rounds!(20..40, K[1], |x, y, z| x ^ y ^ z);
        rounds!(40..60, K[2], |x, y, z| (x & y) ^ (x & z) ^ (y & z));
        rounds!(60..80, K[3], |x, y, z| x ^ y ^ z);
        for (word, add) in state.iter_mut().zip([a, b, c, d, e]) {
            *word = word.wrapping_add(add);
        }
    }
}
