// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates, at once or in a stream.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_xxh64::{Xxh64, hash, hash_parts};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn hashing_and_streaming_allocate_nothing() {
    let input = [0xa5; 1000];
    let window = CurrentThreadWindow::open();
    let whole = hash(7, black_box(&input));
    let multipart = hash_parts(7, black_box(&input).chunks(33));
    let mut state = Xxh64::with_seed(7);
    for part in black_box(&input).chunks(33) {
        state.update(part);
    }
    black_box(state.finish_with(black_box(&input)));
    let streamed = state.clone().finish();
    assert_eq!(window.close(), Measurement::default());
    assert_eq!(whole, streamed);
    assert_eq!(whole, multipart);
}
