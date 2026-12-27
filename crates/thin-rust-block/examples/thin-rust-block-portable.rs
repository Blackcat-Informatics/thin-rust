// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Pad a message that arrives in parts, and observe a padding that needs a
//! further block. Reject a width with no space for the marker.

#![forbid(unsafe_code)]

use thin_rust_block::{BlockBuffer, SecretBytes, length_block, pad};

/// The count of blocks of `message`, taken in parts of `size` bytes, and the
/// last block.
fn padded(message: &[u8], size: usize) -> (usize, [u8; 64]) {
    let mut count = 0;
    let mut last = [0; 64];
    let mut take = |whole: &[u8]| {
        let (blocks, _) = whole.as_chunks::<64>();
        count += blocks.len();
        if let Some(block) = blocks.last() {
            last = *block;
        }
    };
    let mut buffer = BlockBuffer::<64>::new();
    for part in message.chunks(size) {
        buffer.absorb(part, &mut take);
    }
    let bits = 8 * message.len() as u64;
    buffer.finish(&bits.to_be_bytes(), &mut take);
    (count, last)
}

fn main() {
    let mut buffer = BlockBuffer::<8>::new();
    buffer.absorb_within(4, b"abc", |_| unreachable!());
    assert_eq!(
        buffer.try_finish_within(3, &[], |_| unreachable!()),
        Err(thin_rust_block::FinishError::InvalidWidth)
    );
    assert_eq!(buffer.buffered_len(), 3);

    let (count, last) = padded(b"abc", 1);
    assert_eq!(count, 1);
    assert_eq!(last[..4], *b"abc\x80");
    assert_eq!(last[56..], 24_u64.to_be_bytes());

    let (count, last) = padded(&[0x61; 56], 7);
    assert_eq!(count, 2);
    assert_eq!(last[..56], [0; 56]);
    assert_eq!(last[56..], 448_u64.to_be_bytes());

    let mut block = SecretBytes::<64>::new();
    assert!(pad(&mut block[..], 56, &[1; 8]));
    length_block(&mut block[..], &[1; 8]);
    assert_eq!(block[56..], [1; 8]);
}
