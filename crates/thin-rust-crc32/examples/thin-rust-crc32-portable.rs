// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check a message that carries its CRC-32, find a damaged one, and compare the
//! paths this build can run.

#![forbid(unsafe_code)]

use thin_rust_crc32::{Crc32, Crc32Backend};

const LONGEST: usize = 600;

/// The CRC-32 of the message, if the four bytes after it hold that value.
fn verified(frame: &[u8]) -> Option<u32> {
    let (message, stored) = frame.split_last_chunk::<4>()?;
    let crc = Crc32::checksum(message);
    (crc.to_le_bytes() == *stored).then_some(crc)
}

fn main() {
    let mut frame = *b"123456789\x26\x39\xf4\xcb";
    assert_eq!(verified(&frame), Some(0xCBF4_3926));
    frame[4] ^= 0x10;
    assert_eq!(verified(&frame), None);

    let mut input = [0; LONGEST];
    for (byte, value) in input.iter_mut().zip((0..=u8::MAX).cycle()) {
        *byte = value.wrapping_mul(167);
    }
    for len in 0..=LONGEST {
        let data = &input[..len];
        let mut crc = Crc32::new();
        data.chunks(17).for_each(|part| crc.update(part));
        for path in Crc32Backend::all_available() {
            assert_eq!(path.checksum(data), Some(crc.finalize()));
        }
    }
    let join = thin_rust_crc32::Crc32Combiner::new(100);
    let combined = input
        .as_chunks::<100>()
        .0
        .iter()
        .fold(0, |left, part| join.combine(left, Crc32::checksum(part)));
    assert_eq!(combined, Crc32::checksum(&input));

    // A path of another processor refuses.
    assert!(
        !(Crc32Backend::X86Pclmulqdq.is_available() && Crc32Backend::Aarch64Crc32.is_available())
    );
}
