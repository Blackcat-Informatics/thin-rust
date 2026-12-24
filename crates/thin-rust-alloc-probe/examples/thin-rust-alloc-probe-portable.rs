// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Count one allocation, then confirm that a region without one reports zero.

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

const BYTES: usize = 4096;

fn main() {
    let window = CurrentThreadWindow::open();
    let buffer = black_box(vec![0_u8; BYTES]);
    let measured = window.close();
    assert_eq!(measured.allocations, 1);
    assert_eq!(measured.requested_bytes, BYTES as u64);
    assert!(measured.retained_bytes >= 0);

    let window = CurrentThreadWindow::open();
    let total: u64 = buffer.iter().map(|byte| u64::from(*byte)).sum();
    let measured = window.close();
    assert_eq!(black_box(total), 0);
    assert_eq!(measured.allocations, 0);
    assert_eq!(measured.requested_bytes, 0);
}
