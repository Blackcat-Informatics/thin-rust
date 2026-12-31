// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates, whether it succeeds or refuses.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_x509::{Certificate, read_chain};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const LEAF: &[u8] = &include!("fixtures/p256.rs");
const AUTHORITY: &[u8] = &include!("fixtures/ca.rs");
const PID: &[u8] = &include!("fixtures/pid.rs");

#[test]
fn a_chain_and_its_fields_and_a_refusal_allocate_nothing() {
    let (mut attributes, mut names, mut types) = (0, 0, 0);
    let window = CurrentThreadWindow::open();
    let read = read_chain(black_box(&[LEAF, AUTHORITY, PID]), |_, certificate| {
        attributes += certificate.subject().attributes().count();
        names += certificate
            .subject_alt_names()
            .map_or(0, |names| names.iter().count());
        types += certificate.qc_statements().map_or(0, |statements| {
            statements
                .iter()
                .flatten()
                .filter_map(|statement| statement.types())
                .map(|types| types.iter().count())
                .sum::<usize>()
        });
    });
    let refused = Certificate::parse(black_box(&LEAF[..100])).is_err();
    assert_eq!(window.close(), Measurement::default());
    assert_eq!(read, Ok(()));
    assert!(refused);
    assert_eq!((attributes, names, types), (10, 3, 1));
}
