// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_sha1::{Sha1, Sha1Backend};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// The empty message, one whose padding needs a further block, and whole
/// blocks with a rest.
#[test]
fn every_operation_allocates_nothing_on_any_path() {
    let data = [0xab; 1000];
    for len in [0, 63, 1000] {
        let window = CurrentThreadWindow::open();
        {
            let data = black_box(&data[..len]);
            let expected = Sha1::digest(data);
            assert_ne!(black_box(Sha1Backend::selected().name()), "");
            assert!(Sha1Backend::selected().is_available());
            for path in Sha1Backend::all_available() {
                assert_eq!(Sha1::digest_with_backend(path, data), Some(expected));
                let Some(mut hasher) = Sha1::with_backend(path) else {
                    unreachable!("the path is available")
                };
                for part in data.chunks(300) {
                    hasher.update(part);
                }
                assert_eq!(hasher.clone().finalize(), expected);
                assert_eq!(hasher.finalize_reset(), expected);
                hasher.update(data);
                hasher.reset();
                assert_eq!(hasher.finalize(), Sha1::new().finalize());
                assert_eq!(Sha1::default().finalize(), Sha1::digest(b""));
            }
        }
        assert_eq!(window.close(), Measurement::default(), "{len} bytes");
    }
}
