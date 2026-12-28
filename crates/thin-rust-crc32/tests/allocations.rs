// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_crc32::{Crc32, Crc32Backend};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn no_operation_allocates() {
    for len in [0, 1, 64, 256, 65_537] {
        let data = vec![0x5a; len];
        let window = CurrentThreadWindow::open();
        let whole = Crc32::checksum(black_box(&data));
        let mut crc = Crc32::new();
        data.chunks(65).for_each(|part| crc.update(part));
        let mut agree = crc.finalize() == whole;
        let (left, right) = data.split_at(len / 2);
        agree &= Crc32::combine(
            Crc32::checksum(left),
            Crc32::checksum(right),
            right.len() as u64,
        ) == whole;
        let join = thin_rust_crc32::Crc32Combiner::new(right.len() as u64);
        agree &= join.combine(Crc32::checksum(left), Crc32::checksum(right)) == whole;
        for path in Crc32Backend::all_available() {
            agree &= path.checksum(&data) == Some(whole);
        }
        let selected = Crc32Backend::selected();
        agree &= selected.is_available() && !selected.name().is_empty();
        agree &= Crc32::default().finalize() == 0;
        crc.reset();
        agree &= crc.finalize() == 0;
        let cost = window.close();
        assert!(agree, "length {len}");
        assert_eq!(cost, Measurement::default(), "length {len}");
    }
}
