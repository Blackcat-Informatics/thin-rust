// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Neither function allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_fnv::{BASIS, fnv1a64, fold};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn hashing_allocates_nothing() {
    let window = CurrentThreadWindow::open();
    let whole = fnv1a64(black_box(b"foobar"));
    let parts = fold(fold(BASIS, black_box(b"foo")), black_box(b"bar"));
    assert_eq!(window.close(), Measurement::default());
    assert_eq!(whole, parts);
}
