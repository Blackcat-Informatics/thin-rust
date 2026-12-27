// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_frame::Domain;
use thin_rust_multiset::{Multiset256, sorted_preimage_with};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn every_operation_allocates_nothing() {
    const ROWS: Domain = Domain::new(b"example/rows/v1");
    let members = [[1; 32], [2; 32], [2; 32]];
    let window = CurrentThreadWindow::open();
    let mut set = Multiset256::default();
    let inserted = black_box(&members).map(|member| set.insert(member));
    let part = Multiset256::from_parts([5; 32], 2);
    let results = [
        set.combine(part),
        set.subtract(part),
        set.remove(members[0]),
        Multiset256::default().remove(members[0]),
    ];
    set.insert_slice(black_box(&members)).expect("add three");
    set.remove_slice(black_box(&members)).expect("remove three");
    let parts = (black_box(*set.sum()), black_box(set.population()));
    let mut taken = 0;
    set.accounting_preimage_with(ROWS, &mut |part| taken += black_box(part).len());
    sorted_preimage_with(ROWS, black_box(members), &mut |part| {
        taken += black_box(part).len();
    });
    let mut accept = |part: &[u8]| {
        taken += black_box(part).len();
        Ok::<_, ()>(())
    };
    thin_rust_multiset::try_sorted_preimage_with(ROWS, &members, &mut accept).expect("ordered");
    thin_rust_multiset::try_sorted_slice_with(ROWS, &members, accept).expect("ordered");
    assert_eq!(window.close(), Measurement::default());
    assert!(inserted.iter().all(Result::is_ok));
    assert_eq!(
        results.map(|result| result.is_ok()),
        [true, true, true, false]
    );
    assert_eq!(parts, ([4; 32], 2));
    assert_eq!(taken, (23 + 48) + 3 * (23 + 96 + 16));
}
