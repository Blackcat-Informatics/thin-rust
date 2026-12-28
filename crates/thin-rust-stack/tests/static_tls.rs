// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A recursion on a stack of `on_stack` is refused and never overflows, in a program whose
//! thread-local values take as much of that stack as the margin.
//!
//! The GNU C library places the static thread-local values of a program inside the stack
//! that a thread asked for. The block below belongs to this test binary alone, so no other
//! test runs with it. The cases are absent on Linux targets of that library where the crate
//! makes no call: nothing there measures what the values take, and the caller adds it.

#![forbid(unsafe_code)]
#![cfg(not(all(
    target_os = "linux",
    target_env = "gnu",
    not(all(
        target_pointer_width = "64",
        any(
            target_arch = "x86_64",
            all(target_arch = "aarch64", target_endian = "little")
        )
    ))
)))]

use std::cell::Cell;
use std::hint::black_box;

use thin_rust_stack::{
    Context, EXHAUSTED, MarginRefusal, check_margin, level, on_stack, remaining, replace_context,
    replace_floor, reserve,
};

const BLOCK: usize = 128 * 1024;
const BYTES: usize = 512 * 1024;

thread_local! {
    static VALUES: Cell<[u8; BLOCK]> = const { Cell::new([0; BLOCK]) };
}

/// `kib` KiB of frames that make no check, as the work after the last one.
#[inline(never)]
fn unchecked(kib: usize) {
    let frame = [1_u8; 4096];
    black_box(&frame);
    if kib > 4 {
        unchecked(kib - 4);
    }
    black_box(&frame);
}

/// Descends in frames of about 1 KiB until a check refuses, then runs 64 KiB of frames.
#[inline(never)]
fn endless(open: usize) -> (usize, MarginRefusal) {
    let _level = level();
    let frame = [1_u8; 1024];
    black_box(&frame);
    let end = match check_margin() {
        Ok(()) => endless(open + 1),
        Err(refusal) => {
            unchecked(64);
            (open, refusal)
        }
    };
    black_box(&frame);
    end
}

#[test]
fn a_recursion_is_refused_beside_large_thread_local_values() {
    let [plain, reserved, budget, counted] = on_stack(BYTES, || {
        // The reference keeps the block in the program.
        VALUES.with(|values| black_box(values.as_ptr()));
        let left = remaining();
        assert!(left <= BYTES, "{left} bytes left of {BYTES}");
        let plain = endless(0);
        let kept = reserve(64 * 1024);
        assert_eq!(kept.bytes(), 64 * 1024);
        let reserved = endless(0);
        drop(kept);
        let floor = replace_floor(EXHAUSTED);
        let bounded = |levels| {
            replace_context(Context::on_depth(levels));
            replace_floor(floor);
            endless(0)
        };
        [plain, reserved, bounded(usize::MAX), bounded(8)]
    })
    .expect("a thread");
    for (_, refusal) in [plain, reserved, budget, counted] {
        assert_eq!(refusal, MarginRefusal::Exhausted);
    }
    assert!(plain.0 > 100, "{} levels", plain.0);
    assert!(
        reserved.0 < plain.0 && reserved.0 > 50,
        "{} levels inside the reserve, {} without it",
        reserved.0,
        plain.0
    );
    // The two measurements start in different frames, which can cost one level.
    assert!(
        budget.0 == plain.0 || budget.0 + 1 == plain.0,
        "the floor decides inside the budget: {} levels, {} without a budget",
        budget.0,
        plain.0
    );
    assert_eq!(counted.0, 8, "the budget decides above the floor");
}
