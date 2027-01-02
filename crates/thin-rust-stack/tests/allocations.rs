// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The allocations of every public operation: none for the checks, the scopes, the
//! contexts and the budget. A new thread is the one operation that allocates.

#![forbid(unsafe_code)]

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_stack::{
    Context, EXHAUSTED, MARGIN_BYTES, StackError, check_margin, is_low, level, on_stack,
    on_stack_local, on_stack_scoped, remaining, replace_context, replace_floor, reserve, reserved,
    scoped, stack_pointer, try_remaining, walk, walk_is_low, walk_with_cause, widen,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Every operation but `on_stack`, on a stack whose floor is installed. A stack that
/// `on_stack_local` maps is no request to the allocator.
#[test]
fn a_check_allocates_nothing() {
    on_stack(8 * MARGIN_BYTES, || {
        let window = CurrentThreadWindow::open();
        {
            assert!(!is_low());
            assert_eq!(check_margin(), Ok(()));
            assert_eq!(try_remaining().map(|left| left > 0), Ok(true));
            assert!(remaining() > 0);
            let kept = reserve(4096);
            assert!(widen(4096) && scoped());
            assert_eq!((kept.bytes(), reserved()), (4096, 8192));
            drop(kept);
            assert_eq!(walk(|| walk_is_low("roomy")), Ok(false));
            let floor = replace_floor(stack_pointer() - 1024);
            assert_eq!(walk(|| walk_is_low("low")), Err("low"));
            assert!(walk_with_cause(|| walk_is_low("low")).is_err());
            replace_floor(EXHAUSTED);
            assert!(is_low());
            replace_floor(floor);
            let caller = replace_context(Context::on_depth(1));
            replace_floor(floor);
            drop(level());
            replace_context(Context::on_floor(floor));
            replace_context(caller);
            let local = on_stack_local(4 * MARGIN_BYTES, remaining);
            assert!(matches!(local, Ok(_) | Err(StackError::Unsupported)));
        }
        assert_eq!(window.close(), Measurement::default());
    })
    .expect("a thread");
}

/// The first check of a thread reads its floor and asks the allocator of the program for
/// nothing. What a C library takes from its own allocator during the call is not counted.
#[test]
fn a_read_of_the_floor_takes_nothing_from_the_allocator_of_the_program() {
    std::thread::spawn(|| {
        let window = CurrentThreadWindow::open();
        let first = try_remaining();
        let second = is_low();
        assert_eq!(window.close(), Measurement::default());
        assert_eq!(first.is_err(), second);
    })
    .join()
    .expect("a thread");
}

/// A thread of a stated size costs the calling thread the allocations of the standard
/// library's thread start, and leaves none behind.
#[test]
fn a_new_stack_costs_one_thread_start() {
    // The first thread of a process may set up state that stays.
    on_stack(2 * MARGIN_BYTES, || ()).expect("a thread");
    let window = CurrentThreadWindow::open();
    let sum = on_stack(2 * MARGIN_BYTES, || 1_u8).expect("a thread");
    let own = window.close();
    assert_eq!(sum, 1);
    let window = CurrentThreadWindow::open();
    let borrowed = on_stack_scoped(2 * MARGIN_BYTES, || sum).expect("a thread");
    let scoped = window.close();
    assert_eq!(borrowed, 1);
    let window = CurrentThreadWindow::open();
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(2 * MARGIN_BYTES)
            .spawn_scoped(scope, || sum)
            .expect("a thread")
            .join()
            .expect("a value")
    });
    let standard = window.close();
    assert!(standard.allocations > 0);
    assert_eq!(own.allocations, standard.allocations);
    assert_eq!(scoped.allocations, standard.allocations);
}
