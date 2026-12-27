// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What each public path allocates.

#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_hex::{
    Digest32, HexBackend, HexError, Lower, Upper, decode_32, decode_32_canonical,
    decode_canonical_to_slice, decode_to_slice, decoded_len, encode_to_slice,
    encode_upper_to_slice, nibble, parse_u32,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn measured<T>(work: impl FnOnce() -> T) -> (T, Measurement) {
    let window = CurrentThreadWindow::open();
    let result = black_box(work());
    (result, window.close())
}

/// Below and above the length switch, and across a rendering chunk.
#[test]
fn caller_buffer_paths_allocate_nothing() {
    for len in [0, 32, 33, 300, 4096] {
        let bytes = vec![0xab; len];
        let mut out = vec![0; 2 * len];
        let mut back = vec![0; len];
        let mut sink = String::with_capacity(4 * len);
        let ((), cost) = measured(|| {
            assert!(encode_upper_to_slice(&bytes, &mut out).is_ok());
            assert!(encode_to_slice(&bytes, &mut out).is_ok_and(|text| {
                thin_rust_hex::decoded_bytes(text).is_ok_and(|v| v.eq(bytes.iter().copied()))
                    && decoded_len(text) == Ok(len)
                    && decode_to_slice(text, &mut back) == Ok(len)
                    && decode_canonical_to_slice(text, &mut back) == Ok(len)
            }));
            assert_eq!(
                thin_rust_hex::decode_in_place(&mut out),
                Ok(bytes.as_slice())
            );
            assert!(write!(sink, "{}{}", Lower(&bytes), Upper(&bytes)).is_ok());
            for backend in HexBackend::all_available() {
                assert_eq!(backend.encode(&bytes, &mut out), Some(()));
            }
        });
        assert_eq!(cost, Measurement::default(), "length {len}");
        assert_eq!(back, bytes);
    }
}

#[test]
fn fixed_readers_digits_and_refusals_allocate_nothing() {
    let text = "ab".repeat(32);
    let late = format!("{text}0g");
    let ((), cost) = measured(|| {
        assert_eq!(decode_32(&text), Some([0xab; 32]));
        assert_eq!(decode_32_canonical(&text), Some([0xab; 32]));
        assert_eq!(Digest32::from_hex(&text), Some(Digest32::new([0xab; 32])));
        assert_eq!(nibble(b'f'), Some(15));
        assert_eq!(parse_u32(b"41"), Some(0x41));
        assert_eq!(
            decode_to_slice(&late, &mut [0; 33]),
            Err(HexError::InvalidDigit {
                offset: 65,
                byte: b'g'
            })
        );
    });
    assert_eq!(cost, Measurement::default());
}

/// A refused text reserves no buffer, even for a late error.
#[cfg(feature = "std")]
#[test]
fn an_owned_result_is_one_allocation_of_its_exact_size() {
    use thin_rust_hex::{decode, decode_canonical, encode, encode_into, encode_upper};

    for (len, size) in [(32, 32), (4096, 4096)] {
        let bytes = vec![0xab; len];
        let (mut text, cost) = measured(|| encode(&bytes));
        assert_eq!((cost.allocations, cost.requested_bytes), (1, 2 * size));
        let (_, cost) = measured(|| encode_upper(&bytes));
        assert_eq!((cost.allocations, cost.requested_bytes), (1, 2 * size));
        let (back, cost) = measured(|| decode(&text));
        assert_eq!((cost.allocations, cost.requested_bytes), (1, size));
        assert_eq!(back, Ok(bytes.clone()));

        let mut out = String::with_capacity(2 * len);
        let ((), cost) = measured(|| encode_into(&bytes, &mut out));
        assert_eq!(cost, Measurement::default());
        assert_eq!(out, text);

        text.replace_range(2 * len - 1.., "G");
        for read in [decode, decode_canonical] {
            let (refused, cost) = measured(|| read(&text));
            assert_eq!(cost, Measurement::default());
            assert_eq!(refused.map_err(|error| error.offset()), Err(2 * len - 1));
        }
    }
    let (empty, cost) = measured(|| (encode(&[]), decode("")));
    assert_eq!(empty, (String::new(), Ok(Vec::new())));
    assert_eq!(cost, Measurement::default());
}
