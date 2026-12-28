// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Count one allocation, then confirm that a region without one reports zero.

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

const BYTES: u32 = 4096;

fn main() {
    let Ok(((), detail)) = thin_rust_alloc_probe::try_measure_process(|| {
        assert_eq!(
            thin_rust_alloc_probe::try_measure_process(|| unreachable!()),
            Err(thin_rust_alloc_probe::WindowBusy)
        );
    }) else {
        unreachable!()
    };
    assert_eq!(detail.fresh_allocations, 0);
    let window = CurrentThreadWindow::open();
    let buffer = black_box(vec![0_u8; BYTES as usize]);
    let measured = window.close();
    assert_eq!(measured.allocations, 1);
    assert_eq!(measured.requested_bytes, u64::from(BYTES));
    assert_eq!(measured.retained_bytes, i64::from(BYTES));

    let window = CurrentThreadWindow::open();
    assert!(CurrentThreadWindow::try_open().is_err());
    let total: u64 = buffer.iter().map(|byte| u64::from(*byte)).sum();
    let measured = window.close();
    assert_eq!(black_box(total), 0);
    assert_eq!(measured.allocations, 0);
    assert_eq!(measured.requested_bytes, 0);
}
