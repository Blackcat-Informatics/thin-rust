// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every path against the definition, streaming at each split, and the
//! selection.

#![forbid(unsafe_code)]

mod support;

use support::{by_definition, sample};
use thin_rust_crc32::{Crc32, Crc32Backend};

/// Three of the widest steps and every tail below one, so that each count of
/// whole blocks, chunks and bytes after them occurs, and with it the length one
/// below and one above each step of 4, 8, 16, 64, 128 and 256 bytes.
const LONGEST: usize = 3 * 256 + 255;

#[test]
fn every_path_agrees_at_every_length() {
    let input = sample(LONGEST + 1);
    for len in 0..=LONGEST {
        // The second start is never aligned.
        for data in [&input[..len], &input[1..=len]] {
            let expected = by_definition(data);
            assert_eq!(
                Crc32::checksum(data),
                expected,
                "whole slice of {len} bytes"
            );
            for path in Crc32Backend::all_available() {
                let found = path.checksum(data);
                assert_eq!(found, Some(expected), "{} {len}", path.name());
            }
        }
    }
}

/// A single set bit anywhere reaches the result through each fold.
#[test]
fn every_path_agrees_on_every_single_bit() {
    let mut data = [0; 600];
    for at in 0..data.len() {
        for bit in 0..8 {
            data[at] = 1 << bit;
            let expected = Crc32Backend::Portable.checksum(&data);
            for path in Crc32Backend::all_available() {
                assert_eq!(path.checksum(&data), expected, "{} {at}", path.name());
            }
        }
        data[at] = 0;
    }
}

#[test]
fn every_split_gives_the_value_of_the_whole() {
    let data = sample(600);
    let expected = by_definition(&data);
    for path in Crc32Backend::all_available() {
        let Some(mut crc) = path.hasher() else {
            unreachable!("the path is available")
        };
        for split in 0..=data.len() {
            crc.reset();
            crc.update(&data[..split]);
            assert_eq!(crc.finalize(), by_definition(&data[..split]));
            crc.update(&data[split..]);
            assert_eq!(crc.finalize(), expected, "{} at {split}", path.name());
        }
    }
    let mut crc = Crc32::default();
    data.chunks(7).for_each(|part| crc.update(part));
    assert_eq!(crc.finalize(), expected);
}

#[test]
fn a_path_runs_exactly_where_it_is_available() {
    for &path in Crc32Backend::ALL {
        let available = path.is_available();
        assert_eq!(path.hasher().is_some(), available, "{}", path.name());
        assert_eq!(path.checksum(b"a").is_some(), available, "{}", path.name());
    }
    assert!(Crc32Backend::Portable.is_available());
}

/// Whether the processor has a feature, or without `std` whether the build
/// target states it.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! has {
    ($detected:ident, $feature:tt) => {{
        #[cfg(feature = "std")]
        let has = std::arch::$detected!($feature);
        #[cfg(not(feature = "std"))]
        let has = cfg!(target_feature = $feature);
        has
    }};
}

#[test]
fn the_selected_path_follows_the_features() {
    let mut expected = Crc32Backend::Portable;
    #[cfg(target_arch = "x86_64")]
    if has!(is_x86_feature_detected, "pclmulqdq") && has!(is_x86_feature_detected, "sse4.1") {
        expected = Crc32Backend::X86Pclmulqdq;
        if has!(is_x86_feature_detected, "avx512f") && has!(is_x86_feature_detected, "vpclmulqdq") {
            expected = Crc32Backend::X86Avx512Vpclmulqdq;
        }
    }
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if has!(is_aarch64_feature_detected, "crc") {
        expected = Crc32Backend::Aarch64Crc32;
    }
    assert_eq!(Crc32Backend::selected(), expected);
    // The default state runs on the selected path and shows it.
    expected = Crc32Backend::selected();
    assert_eq!(
        format!("{:?}", Crc32::new()),
        format!("Crc32 {{ value: 0x00000000, backend: {expected:?}, .. }}")
    );
}
