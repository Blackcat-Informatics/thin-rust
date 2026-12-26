// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates.

#![forbid(unsafe_code)]

use std::hash::{BuildHasher, Hasher};
use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_fixed_hash::{FixedHasher, FixedState, hash_one, pack_short_bytes};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// One length for each way a slice is taken.
#[test]
fn every_operation_allocates_nothing() {
    let data = [0xa5; 1000];
    for len in [0, 3, 8, 16, 32, 64, 1000] {
        let bytes = black_box(&data[..len]);
        let window = CurrentThreadWindow::open();
        {
            let state = FixedState::new();
            let mut hasher = state.build_hasher();
            hasher.write(bytes);
            let written = hasher.finish();
            let mut checked = FixedHasher::default();
            assert_eq!(checked.try_write(bytes, &mut |_| Err(())), Err(()));
            assert_eq!(checked.try_write(bytes, &mut |_| Ok::<_, ()>(())), Ok(()));
            assert_eq!(checked.clone().finish(), written);
            hasher.write_u8(1);
            hasher.write_u16(2);
            hasher.write_u32(3);
            hasher.write_u64(4);
            hasher.write_u128(5);
            hasher.write_usize(6);
            black_box(hasher.finish());
            let terminal = FixedHasher::hash_terminal(1, bytes);
            let tried = FixedHasher::try_hash_terminal(1, bytes, &mut |_| Ok::<_, ()>(()));
            assert_eq!(tried, Ok(terminal));
            assert_eq!(hash_one(bytes), state.hash_one(bytes));
            black_box(pack_short_bytes(&bytes[..len.min(16)]));
        }
        assert_eq!(window.close(), Measurement::default(), "{len} bytes");
    }
}
