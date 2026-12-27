// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_block::{BlockBuffer, SecretArray, SecretBytes, length_block, pad};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn every_operation_allocates_nothing() {
    let data = [0xab; 200];
    let window = CurrentThreadWindow::open();
    {
        let mut buffer = BlockBuffer::<64>::new();
        for part in black_box(&data).chunks(70) {
            buffer.absorb(part, |whole| {
                black_box(whole);
            });
        }
        let mut fork = buffer.clone();
        buffer.finish(&[7; 8], |whole| {
            black_box(whole);
        });
        fork.try_finish_within(64, &[7; 8], |whole| {
            black_box(whole);
        })
        .unwrap();

        let mut block = SecretBytes::<64>::new();
        if pad(&mut block[..], black_box(60), &[7; 8]) {
            length_block(&mut block[..], &[7; 8]);
        }
        let copy = block.clone();
        block.clear();
        black_box(&copy);

        let mut words = SecretArray::from_array([black_box(7_u64); 25]);
        let copy = words.clone();
        words.clear();
        let empty = SecretArray::<u64, 35>::default();
        black_box((&copy, &empty));
    }
    assert_eq!(window.close(), Measurement::default());
}
