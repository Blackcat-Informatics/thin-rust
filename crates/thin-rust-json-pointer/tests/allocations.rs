// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No public operation allocates, including its refusals.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_json_pointer::{
    PointerError, Tokens, decode_token_to_slice, encode_token_to_slice, validate,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn caller_buffer_paths_and_refusals_allocate_nothing() {
    let mut buffer = [0; 64];
    let window = CurrentThreadWindow::open();
    let count = Tokens::new(black_box("/a~1b/c/d~0")).map(Iterator::count);
    assert_eq!(count, Ok(3));
    assert_eq!(
        encode_token_to_slice(black_box("a/b~c"), &mut buffer),
        Ok(7)
    );
    assert_eq!(
        decode_token_to_slice(black_box("a~1b~0c"), &mut buffer),
        Ok(5)
    );
    assert_eq!(
        validate(black_box("/a~2")),
        Err(PointerError::InvalidEscape {
            offset: 2,
            byte: b'2'
        })
    );
    assert_eq!(
        encode_token_to_slice("a/b", &mut buffer[..2]),
        Err(PointerError::OutputTooShort {
            needed: 4,
            available: 2
        })
    );
    assert_eq!(window.close(), Measurement::default());
}
