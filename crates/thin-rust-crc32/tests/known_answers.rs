// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Published and independently computed values, on every path this host runs.
//!
//! The check value is the one of CRC-32/ISO-HDLC in the CRC catalogue. The
//! values of the longer inputs were computed by the `zlib.crc32` function of
//! Python 3.13.5 with zlib 1.3.1, used as a black box, over the first bytes of
//! `support::sample`.

#![forbid(unsafe_code)]

mod support;

use support::{by_definition, sample};
use thin_rust_crc32::{Crc32, Crc32Backend};

const CHECK: (&[u8], u32) = (b"123456789", 0xCBF4_3926);

const SAMPLES: [(usize, u32); 17] = [
    (1, 0x98dd_4acc),
    (15, 0xee89_763e),
    (16, 0xcced_9493),
    (17, 0xc079_eb49),
    (63, 0xb892_85e5),
    (64, 0xfc0e_7089),
    (65, 0xea26_2339),
    (255, 0x8b90_28ca),
    (256, 0xbd39_0844),
    (257, 0x766e_12e8),
    (319, 0x3d97_d379),
    (320, 0xd052_eb54),
    (512, 0xf837_2834),
    (1000, 0xf768_d821),
    (4096, 0x6931_ca14),
    (65_537, 0x9768_c537),
    (1 << 20, 0x4088_1727),
];

#[test]
fn every_path_gives_the_published_and_the_reference_values() {
    let input = sample(1 << 20);
    let samples = SAMPLES.iter().map(|&(len, crc)| (&input[..len], crc));
    for (data, expected) in samples.chain([CHECK, (b"", 0)]) {
        let len = data.len();
        assert_eq!(by_definition(data), expected, "definition, length {len}");
        assert_eq!(Crc32::checksum(data), expected, "length {len}");
        for path in Crc32Backend::all_available() {
            let found = path.checksum(data);
            assert_eq!(found, Some(expected), "{}, length {len}", path.name());
        }
    }
}

/// A receiver that runs the CRC on over the stored value finds the same
/// residue for every message.
#[test]
fn a_message_followed_by_its_crc_leaves_the_residue() {
    for len in [0, 9, 300] {
        let mut message = sample(len);
        let crc = Crc32::checksum(&message);
        message.extend_from_slice(&crc.to_le_bytes());
        assert_eq!(!Crc32::checksum(&message), 0xDEBB_20E3, "length {len}");
    }
}

#[test]
fn independent_checksums_compose_in_order_with_wide_lengths() {
    let (bytes, expected) = CHECK;
    for split in 0..=bytes.len() {
        let (left, right) = bytes.split_at(split);
        let join = thin_rust_crc32::Crc32Combiner::new(right.len() as u64);
        assert_eq!(
            join.combine(Crc32::checksum(left), Crc32::checksum(right)),
            expected
        );
        assert_eq!(
            Crc32::combine(
                Crc32::checksum(left),
                Crc32::checksum(right),
                right.len() as u64
            ),
            expected
        );
    }
    let mut repeated = Crc32::checksum(b"x");
    let mut length = 1_u64;
    for _ in 0..33 {
        let twice = Crc32::combine(repeated, repeated, length);
        let prefix = Crc32::combine(expected, repeated, length);
        let join = thin_rust_crc32::Crc32Combiner::new(length);
        assert_eq!(join.combine(expected, repeated), prefix);
        assert_eq!(join.combine(repeated, repeated), twice);
        assert_eq!(
            Crc32::combine(prefix, repeated, length),
            Crc32::combine(expected, twice, 2 * length)
        );
        length *= 2;
        repeated = twice;
    }
}
