// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No public operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_sha3::{Sha3, Shake};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// The empty message, one inside a block and several blocks with a rest.
const LENGTHS: [usize; 3] = [0, 71, 1000];

/// `new`, `default`, `digest`, `update`, `clone` and both finalizers.
fn hasher<const OUT: usize>(data: &[u8]) {
    let window = CurrentThreadWindow::open();
    let expected = Sha3::<OUT>::digest(black_box(data));
    for mut hasher in [Sha3::<OUT>::new(), Sha3::<OUT>::default()] {
        for part in data.chunks(300) {
            hasher.update(part);
        }
        assert_eq!(hasher.clone().finalize(), expected);
        assert_eq!(hasher.finalize_reset(), expected);
        assert_eq!(hasher.finalize(), Sha3::<OUT>::digest(&[]));
    }
    assert_eq!(window.close(), Measurement::default());
}

/// `new`, `default`, `digest`, `update`, both finalizers, `squeeze` and the clones
/// of a sponge and a reader.
fn sponge<const SECURITY: usize>(data: &[u8]) {
    let window = CurrentThreadWindow::open();
    let mut expected = [0; 500];
    Shake::<SECURITY>::digest(black_box(data), &mut expected);
    for mut sponge in [Shake::<SECURITY>::new(), Shake::<SECURITY>::default()] {
        for part in data.chunks(300) {
            sponge.update(part);
        }
        let mut reader = sponge.clone().finalize();
        let mut out = [0; 500];
        for part in out.chunks_mut(171) {
            reader.squeeze(part);
        }
        assert_eq!(out, expected);
        sponge.finalize_into_reset(&mut out);
        assert_eq!(out, expected);
        sponge.update(data);
        let mut last = sponge.finalize();
        last.clone().squeeze(&mut out);
        assert_eq!(out, expected);
        last.squeeze(&mut out);
        assert_eq!(out, expected);
    }
    assert_eq!(window.close(), Measurement::default());
}

#[test]
fn no_operation_allocates() {
    let data = [0xab; 1000];
    for len in LENGTHS {
        let data = &data[..len];
        hasher::<28>(data);
        hasher::<32>(data);
        hasher::<48>(data);
        hasher::<64>(data);
        sponge::<128>(data);
        sponge::<256>(data);
    }
}
