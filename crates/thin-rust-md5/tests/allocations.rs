// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_md5::Md5;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// The empty message, one whose padding needs a further block, and whole
/// blocks with a rest.
#[test]
fn every_operation_allocates_nothing() {
    let data = [0xab; 1000];
    for len in [0, 63, 1000] {
        let window = CurrentThreadWindow::open();
        {
            let data = black_box(&data[..len]);
            let expected = Md5::digest(data);
            for mut hasher in [Md5::new(), Md5::default()] {
                for part in data.chunks(300) {
                    hasher.update(part);
                }
                assert_eq!(hasher.clone().finalize(), expected);
                assert_eq!(hasher.finalize_reset(), expected);
                hasher.update(b"discarded");
                hasher.reset();
                hasher.update(data);
                assert_eq!(hasher.finalize(), expected);
            }
        }
        assert_eq!(window.close(), Measurement::default(), "{len} bytes");
    }
}
