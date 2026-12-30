// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No public operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_base64::{
    Base64Decoder, Base64Error, Whitespace, decode_to_slice, decode_url_to_slice, encode_to_slice,
    encode_url_to_slice,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn caller_buffer_paths_and_refusals_allocate_nothing() {
    let bytes = [0xab; 300];
    let (mut text, mut back) = ([0; 400], [0; 300]);
    let window = CurrentThreadWindow::open();
    assert_eq!(encode_to_slice(black_box(&bytes), &mut text), Ok(400));
    assert_eq!(
        decode_to_slice(&text, Whitespace::Refuse, &mut back),
        Ok(300)
    );
    assert_eq!(encode_url_to_slice(black_box(&bytes), &mut text), Ok(400));
    assert_eq!(decode_url_to_slice(&text, &mut back), Ok(300));
    assert!(black_box(decode_url_to_slice(b"=", &mut back)).is_err());
    assert_eq!(encode_to_slice(black_box(&bytes), &mut text), Ok(400));
    let mut reader = Base64Decoder::new(Whitespace::Skip);
    assert_eq!(reader.feed(&text, &mut back), Ok(300));
    assert_eq!(reader.finish(), Ok(()));
    assert_eq!(
        black_box(reader.feed(b"A", &mut back)),
        Ok(0),
        "an unpadded text can go on"
    );
    assert!(matches!(
        black_box(reader.finish()),
        Err(Base64Error::IncompleteGroup { .. })
    ));
    assert_eq!(window.close(), Measurement::default());
    assert_eq!(back, bytes);
}
