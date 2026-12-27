// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No function allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_mix::{
    lcg64_next, signed_unit, signed_unit_next, signed_unit_next_nonzero, signed_unit_nonzero,
    signed_unit_step, signed_unit_step_nonzero, splitmix64_finalize, splitmix64_next,
    splitmix64_step,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn drawing_and_mixing_allocate_nothing() {
    let mut state = black_box(1);
    let window = CurrentThreadWindow::open();
    black_box(splitmix64_finalize(state));
    black_box(splitmix64_step(state));
    black_box(splitmix64_next(&mut state));
    black_box(lcg64_next(&mut state, 1));
    black_box(signed_unit(state));
    black_box(signed_unit_nonzero(state, 0.5));
    black_box(signed_unit_next(&mut state));
    black_box(signed_unit_next_nonzero(&mut state, 0.5));
    black_box(signed_unit_step(&mut state));
    black_box(signed_unit_step_nonzero(&mut state, 0.5));
    let mut words = [0; 7];
    thin_rust_mix::fill_splitmix64(&mut state, black_box(&mut words));
    let mut numbers = [0.0; 5];
    thin_rust_mix::fill_signed_unit(&mut state, black_box(&mut numbers));
    thin_rust_mix::fill_signed_unit_nonzero(&mut state, black_box(&mut numbers), 0.5);
    black_box((words, numbers));
    assert_eq!(window.close(), Measurement::default());
}
