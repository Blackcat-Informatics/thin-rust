// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The constants and the portable compression functions, which define the
//! result of every other path.

/// The round constants of SHA-224 and SHA-256 (FIPS 180-4 §4.2.2).
pub(crate) const K32: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// The round constants of SHA-384 and SHA-512 (FIPS 180-4 §4.2.3).
pub(crate) const K64: [u64; 80] = [
    0x428a_2f98_d728_ae22,
    0x7137_4491_23ef_65cd,
    0xb5c0_fbcf_ec4d_3b2f,
    0xe9b5_dba5_8189_dbbc,
    0x3956_c25b_f348_b538,
    0x59f1_11f1_b605_d019,
    0x923f_82a4_af19_4f9b,
    0xab1c_5ed5_da6d_8118,
    0xd807_aa98_a303_0242,
    0x1283_5b01_4570_6fbe,
    0x2431_85be_4ee4_b28c,
    0x550c_7dc3_d5ff_b4e2,
    0x72be_5d74_f27b_896f,
    0x80de_b1fe_3b16_96b1,
    0x9bdc_06a7_25c7_1235,
    0xc19b_f174_cf69_2694,
    0xe49b_69c1_9ef1_4ad2,
    0xefbe_4786_384f_25e3,
    0x0fc1_9dc6_8b8c_d5b5,
    0x240c_a1cc_77ac_9c65,
    0x2de9_2c6f_592b_0275,
    0x4a74_84aa_6ea6_e483,
    0x5cb0_a9dc_bd41_fbd4,
    0x76f9_88da_8311_53b5,
    0x983e_5152_ee66_dfab,
    0xa831_c66d_2db4_3210,
    0xb003_27c8_98fb_213f,
    0xbf59_7fc7_beef_0ee4,
    0xc6e0_0bf3_3da8_8fc2,
    0xd5a7_9147_930a_a725,
    0x06ca_6351_e003_826f,
    0x1429_2967_0a0e_6e70,
    0x27b7_0a85_46d2_2ffc,
    0x2e1b_2138_5c26_c926,
    0x4d2c_6dfc_5ac4_2aed,
    0x5338_0d13_9d95_b3df,
    0x650a_7354_8baf_63de,
    0x766a_0abb_3c77_b2a8,
    0x81c2_c92e_47ed_aee6,
    0x9272_2c85_1482_353b,
    0xa2bf_e8a1_4cf1_0364,
    0xa81a_664b_bc42_3001,
    0xc24b_8b70_d0f8_9791,
    0xc76c_51a3_0654_be30,
    0xd192_e819_d6ef_5218,
    0xd699_0624_5565_a910,
    0xf40e_3585_5771_202a,
    0x106a_a070_32bb_d1b8,
    0x19a4_c116_b8d2_d0c8,
    0x1e37_6c08_5141_ab53,
    0x2748_774c_df8e_eb99,
    0x34b0_bcb5_e19b_48a8,
    0x391c_0cb3_c5c9_5a63,
    0x4ed8_aa4a_e341_8acb,
    0x5b9c_ca4f_7763_e373,
    0x682e_6ff3_d6b2_b8a3,
    0x748f_82ee_5def_b2fc,
    0x78a5_636f_4317_2f60,
    0x84c8_7814_a1f0_ab72,
    0x8cc7_0208_1a64_39ec,
    0x90be_fffa_2363_1e28,
    0xa450_6ceb_de82_bde9,
    0xbef9_a3f7_b2c6_7915,
    0xc671_78f2_e372_532b,
    0xca27_3ece_ea26_619c,
    0xd186_b8c7_21c0_c207,
    0xeada_7dd6_cde0_eb1e,
    0xf57d_4f7f_ee6e_d178,
    0x06f0_67aa_7217_6fba,
    0x0a63_7dc5_a2c8_98a6,
    0x113f_9804_bef9_0dae,
    0x1b71_0b35_131c_471b,
    0x28db_77f5_2304_7d84,
    0x32ca_ab7b_40c7_2493,
    0x3c9e_be0a_15c9_bebc,
    0x431d_67c4_9c10_0d4c,
    0x4cc5_d4be_cb3e_42b6,
    0x597f_299c_fc65_7e2a,
    0x5fcb_6fab_3ad6_faec,
    0x6c44_198c_4a47_5817,
];

/// The initial hash value of SHA-224 (FIPS 180-4 §5.3.2).
pub(crate) const IV224: [u32; 8] = [
    0xc105_9ed8,
    0x367c_d507,
    0x3070_dd17,
    0xf70e_5939,
    0xffc0_0b31,
    0x6858_1511,
    0x64f9_8fa7,
    0xbefa_4fa4,
];

/// The initial hash value of SHA-256 (FIPS 180-4 §5.3.3).
pub(crate) const IV256: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// The initial hash value of SHA-384 (FIPS 180-4 §5.3.4).
pub(crate) const IV384: [u64; 8] = [
    0xcbbb_9d5d_c105_9ed8,
    0x629a_292a_367c_d507,
    0x9159_015a_3070_dd17,
    0x152f_ecd8_f70e_5939,
    0x6733_2667_ffc0_0b31,
    0x8eb4_4a87_6858_1511,
    0xdb0c_2e0d_64f9_8fa7,
    0x47b5_481d_befa_4fa4,
];

/// The initial hash value of SHA-512 (FIPS 180-4 §5.3.5).
pub(crate) const IV512: [u64; 8] = [
    0x6a09_e667_f3bc_c908,
    0xbb67_ae85_84ca_a73b,
    0x3c6e_f372_fe94_f82b,
    0xa54f_f53a_5f1d_36f1,
    0x510e_527f_ade6_82d1,
    0x9b05_688c_2b3e_6c1f,
    0x1f83_d9ab_fb41_bd6b,
    0x5be0_cd19_137e_2179,
];

// FIPS 180-4 §6.2.2 and §6.4.2 are one computation on two word lengths, with
// their own rotation distances (§4.1.2 and §4.1.3) and round constants. The
// schedule keeps the last sixteen words, and each later round extends it by
// the word it takes.
// Eight rounds rename the working variables back to their first places, so
// no round moves them.
macro_rules! portable {
    ($(#[$meta:meta])* $name:ident, $word:ty, $bytes:literal, $block:literal, $k:ident,
     ($s0a:literal, $s0b:literal, $s0c:literal),
     ($s1a:literal, $s1b:literal, $s1c:literal),
     ($b0a:literal, $b0b:literal, $b0c:literal),
     ($b1a:literal, $b1b:literal, $b1c:literal)) => {
        $(#[$meta])*
        pub(crate) fn $name(state: &mut [$word; 8], whole: &[u8], tail: &[u8]) {
            for input in [whole, tail] {
                for block in input.as_chunks::<$block>().0 {
                    let mut w = [0; 16];
                    for (word, bytes) in w.iter_mut().zip(block.as_chunks::<$bytes>().0) {
                        *word = <$word>::from_be_bytes(*bytes);
                    }
                    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
                    macro_rules! loaded {
                        ($i:expr) => {
                            w[$i]
                        };
                    }
                    macro_rules! extended {
                        ($i:expr) => {{
                            let (x, y): ($word, $word) = (w[($i + 1) & 15], w[($i + 14) & 15]);
                            let low = x.rotate_right($s0a) ^ x.rotate_right($s0b) ^ (x >> $s0c);
                            let high = y.rotate_right($s1a) ^ y.rotate_right($s1b) ^ (y >> $s1c);
                            w[$i] = w[$i]
                                .wrapping_add(low)
                                .wrapping_add(w[($i + 9) & 15])
                                .wrapping_add(high);
                            w[$i]
                        }};
                    }
                    macro_rules! round {
                        ($a:ident $b:ident $c:ident $d:ident $e:ident $f:ident $g:ident $h:ident,
                         $i:expr, $constants:ident, $next:ident) => {
                            let choose = $g ^ ($e & ($f ^ $g));
                            let majority = ($a & $b) | (($a | $b) & $c);
                            let low =
                                $a.rotate_right($b0a) ^ $a.rotate_right($b0b) ^ $a.rotate_right($b0c);
                            let high =
                                $e.rotate_right($b1a) ^ $e.rotate_right($b1b) ^ $e.rotate_right($b1c);
                            let first = $h
                                .wrapping_add(high)
                                .wrapping_add(choose)
                                .wrapping_add($constants[$i])
                                .wrapping_add($next!($i));
                            $d = $d.wrapping_add(first);
                            $h = first.wrapping_add(low).wrapping_add(majority);
                        };
                    }
                    macro_rules! sixteen {
                        ($constants:ident, $next:ident) => {
                            for i in [0, 8] {
                                round!(a b c d e f g h, i, $constants, $next);
                                round!(h a b c d e f g, i + 1, $constants, $next);
                                round!(g h a b c d e f, i + 2, $constants, $next);
                                round!(f g h a b c d e, i + 3, $constants, $next);
                                round!(e f g h a b c d, i + 4, $constants, $next);
                                round!(d e f g h a b c, i + 5, $constants, $next);
                                round!(c d e f g h a b, i + 6, $constants, $next);
                                round!(b c d e f g h a, i + 7, $constants, $next);
                            }
                        };
                    }
                    for (group, constants) in $k.as_chunks::<16>().0.iter().enumerate() {
                        if group == 0 {
                            sixteen!(constants, loaded);
                        } else {
                            sixteen!(constants, extended);
                        }
                    }
                    for (word, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
                        *word = word.wrapping_add(add);
                    }
                }
            }
        }
    };
}

portable!(
    /// Advances the state of SHA-224 or SHA-256 over the whole 64-byte blocks
    /// of both slices, in order.
    compress32,
    u32,
    4,
    64,
    K32,
    (7, 18, 3),
    (17, 19, 10),
    (2, 13, 22),
    (6, 11, 25)
);
portable!(
    /// Advances the state of SHA-384 or SHA-512 over the whole 128-byte blocks
    /// of both slices, in order.
    compress64,
    u64,
    8,
    128,
    K64,
    (1, 8, 7),
    (19, 61, 6),
    (28, 34, 39),
    (14, 18, 41)
);
