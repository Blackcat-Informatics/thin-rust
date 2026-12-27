// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Folding in parts or from a shared prefix needs no allocation.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_fnv::{BASIS, fnv1a64, fold, fold_many, fold_parts};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn hashing_allocates_nothing() {
    let window = CurrentThreadWindow::open();
    let whole = fnv1a64(black_box(b"foobar"));
    let parts = fold(fold(BASIS, black_box(b"foo")), black_box(b"bar"));
    let suffixes: &[&[u8]] = &[b"bar", b"", b"b", b"bar", b"longer"];
    let prefix = fold_parts(BASIS, [b"f".as_slice(), b"", b"oo"]);
    let mut out = [7; 6];
    assert!(fold_many(prefix, suffixes, &mut out[..4]).is_err());
    assert_eq!(out, [7; 6]);
    fold_many(prefix, suffixes, &mut out).unwrap();
    assert_eq!(out[0], whole);
    assert_eq!(out[5], 7);
    for (&result, suffix) in out.iter().zip(suffixes) {
        assert_eq!(result, fold(prefix, suffix));
    }
    assert_eq!(window.close(), Measurement::default());
    assert_eq!(whole, parts);
}
