// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The byte appenders `frame_le` and `frame_be_labelled` grow a vector at
//! most once. A sink needs no allocation from the crate. The separate
//! `frame_le_display` appender can grow a vector at each formatting write.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_frame::{
    Domain, frame_be_labelled_len, frame_be_labelled_with, frame_le_display_with, frame_le_with,
    prefix, try_frame_le_with,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn a_sink_takes_every_frame_without_an_allocation() {
    let field = [0x5a; 300];
    let window = CurrentThreadWindow::open();
    let mut taken = 0;
    let mut sink = |part: &[u8]| taken += black_box(part).len();
    let domain = Domain::new(black_box(b"example/record/v1"));
    frame_le_with(domain.as_bytes(), &mut sink);
    frame_le_with(domain.as_str().as_bytes(), &mut sink);
    frame_le_with(domain.as_ref(), &mut sink);
    sink(&prefix(domain.len()));
    frame_be_labelled_with("label", black_box(&field), &mut sink);
    let rendered = frame_le_display_with(5, &black_box(12345), &mut sink);
    let refused = frame_le_display_with(4, &black_box(12345), &mut sink);
    let admitted = try_frame_le_with(black_box(&field), |part| {
        black_box(part);
        Ok::<(), ()>(())
    });
    let length = frame_be_labelled_len("label", black_box(&field));
    let empty = domain.is_empty();
    assert_eq!(window.close(), Measurement::default());
    assert!(rendered.is_ok() && refused.is_err() && admitted.is_ok() && !empty);
    assert_eq!(length, Some(321));
}

#[cfg(feature = "std")]
#[test]
fn a_vector_grows_once_and_not_where_it_has_room() {
    use thin_rust_frame::{frame_be_labelled, frame_le};

    let field = [0x5a; 300];
    let mut out = Vec::new();
    let window = CurrentThreadWindow::open();
    frame_le(&mut out, black_box(&field));
    let measured = window.close();
    assert_eq!((measured.allocations, measured.requested_bytes), (1, 308));

    let mut out = Vec::new();
    let window = CurrentThreadWindow::open();
    frame_be_labelled(&mut out, "label", black_box(&field));
    let measured = window.close();
    assert_eq!((measured.allocations, measured.requested_bytes), (1, 321));

    let mut out = Vec::with_capacity(308 + 321);
    let window = CurrentThreadWindow::open();
    frame_le(&mut out, black_box(&field));
    frame_be_labelled(&mut out, "label", black_box(&field));
    assert_eq!(window.close(), Measurement::default());
    assert_eq!(out.len(), 308 + 321);
}
