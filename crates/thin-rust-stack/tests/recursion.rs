// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! An endless recursion ends in a refusal on every kind of thread, never in a crash.
//!
//! These cases run on native hosts. The portable example does the same on WebAssembly.

#![forbid(unsafe_code)]

use thin_rust_stack::{
    Context, MarginRefusal, check_margin, level, on_stack, replace_context, try_remaining,
};

const BYTES: usize = 512 * 1024;

/// The number of levels admitted before the refusal.
fn endless(open: usize) -> (usize, MarginRefusal) {
    let _level = level();
    match check_margin() {
        Ok(()) => {
            let deeper = endless(open + 1);
            std::hint::black_box(&open);
            deeper
        }
        Err(refusal) => (open, refusal),
    }
}

#[expect(clippy::expect_used, reason = "a failure here fails the case")]
fn on_a_plain_thread<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(BYTES)
        .spawn(body)
        .expect("a thread")
        .join()
        .expect("a refusal, not a panic")
}

#[test]
fn a_stack_of_a_stated_size_refuses_at_the_margin() {
    let (levels, refusal) = on_stack(BYTES, || endless(0)).expect("a thread");
    assert!(levels > 100, "{levels} levels");
    assert_eq!(refusal, MarginRefusal::Exhausted);
}

/// A thread that the caller did not start through the crate refuses at the margin where
/// the floor can be read, and at the first level where it cannot.
#[test]
fn a_plain_thread_refuses_with_the_cause() {
    let (floor, (levels, refusal)) = on_a_plain_thread(|| (try_remaining(), endless(0)));
    match floor {
        Ok(_) => {
            assert!(levels > 100, "{levels} levels");
            assert_eq!(refusal, MarginRefusal::Exhausted);
        }
        Err(cause) => {
            assert_eq!((levels, refusal), (0, MarginRefusal::UnknownFloor(cause)));
        }
    }
}

/// The smaller bound refuses, whether the floor can be read or not.
#[test]
fn a_plain_thread_with_a_budget_refuses_past_it() {
    let (levels, refusal) = on_a_plain_thread(|| {
        replace_context(Context::on_depth(150));
        endless(0)
    });
    assert_eq!((levels, refusal), (150, MarginRefusal::Exhausted));
}
