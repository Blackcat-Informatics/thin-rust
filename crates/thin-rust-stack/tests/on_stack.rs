// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! `on_stack` on every target, through one runner.
//!
//! The target is `harness = false` and hands its named cases to
//! `thin_rust_testkit::harness`, so they run natively under `cargo test` and on
//! `wasm32-unknown-unknown` in Node:
//!
//! ```text
//! CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node tools/wasm-test-runner.mjs" \
//!     cargo test -p thin-rust-stack --target wasm32-unknown-unknown --test on_stack
//! ```
//!
//! On `wasm32` there is no second thread, so `on_stack` runs its computation inline
//! against the shadow stack's floor: a request larger than what is left above it is
//! refused, typed, and its neighbour inside the floor runs on a stack of the size asked
//! for. Natively every request gets a thread of its own and none is refused.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use thin_rust_stack::{
    Context, EXHAUSTED, MARGIN_BYTES, MarginRefusal, StackError, check_margin, is_low, level,
    on_stack, on_stack_scoped, remaining, replace_context, replace_floor, reserve, reserved,
    stack_pointer, walk, walk_is_low, widen,
};
use thin_rust_testkit::harness::{self, Failed, Trial};

/// A request inside the floor runs, returns its value, and measures a stack of the size
/// it asked for: half a margin is low, four margins are not.
fn an_in_floor_request_runs() -> Result<(), Failed> {
    const BYTES: usize = 4 * MARGIN_BYTES;
    let left = on_stack(BYTES, remaining).map_err(|error| error.to_string())?;
    // Never less than asked for, less the frames already live. Natively the C library
    // may hand a thread a cached stack several times the request, so only `wasm32`, whose
    // floor is installed exactly `BYTES` below the calling frame, bounds it from above.
    if left + MARGIN_BYTES < BYTES || (cfg!(target_arch = "wasm32") && left > BYTES) {
        return Err(format!("{left} bytes left on a {BYTES}-byte stack").into());
    }
    if on_stack(BYTES, is_low).map_err(|error| error.to_string())? {
        return Err("four margins of stack are reported low".into());
    }
    if !on_stack(MARGIN_BYTES / 2, is_low).map_err(|error| error.to_string())? {
        return Err("half a margin of stack is not reported low".into());
    }
    Ok(())
}

/// A request larger than the stack left above the floor is refused with the typed error,
/// and the computation never runs.
fn an_over_floor_request_is_refused() -> Result<(), Failed> {
    let requested = remaining().saturating_add(1024 * 1024);
    match on_stack(requested, || ()) {
        Err(StackError::ExceedsFloor {
            requested: reported,
            available,
        }) if reported == requested && available < requested => Ok(()),
        other => Err(format!("an over-floor request was not refused: {other:?}").into()),
    }
}

/// A scoped request inside the floor runs a computation that borrows the
/// caller's locals — reading one and writing another — and measures a stack of
/// the size it asked for.
fn a_scoped_in_floor_request_borrows_the_caller_s_locals() -> Result<(), Failed> {
    const BYTES: usize = 4 * MARGIN_BYTES;
    let members = [3_u64, 5, 7];
    let mut visits = 0_u32;
    let (sum, left) = on_stack_scoped(BYTES, || {
        visits += 1;
        (members.iter().sum::<u64>(), remaining())
    })
    .map_err(|error| error.to_string())?;
    if sum != 15 || visits != 1 {
        return Err(format!("the borrowed computation saw {sum} and ran {visits} times").into());
    }
    if left + MARGIN_BYTES < BYTES || (cfg!(target_arch = "wasm32") && left > BYTES) {
        return Err(format!("{left} bytes left on a {BYTES}-byte scoped stack").into());
    }
    Ok(())
}

/// A scoped request larger than the stack left above the floor is refused with
/// the typed error, and the borrowing computation never runs.
fn an_over_floor_scoped_request_is_refused() -> Result<(), Failed> {
    let requested = remaining().saturating_add(1024 * 1024);
    let mut ran = false;
    let outcome = on_stack_scoped(requested, || ran = true);
    match outcome {
        Err(StackError::ExceedsFloor {
            requested: reported,
            available,
        }) if reported == requested && available < requested && !ran => Ok(()),
        other => Err(format!("an over-floor scoped request was not refused: {other:?}").into()),
    }
}

/// Fails the case with `what` and both values unless they are equal.
fn same<T: Copy + PartialEq + std::fmt::Debug>(
    what: &str,
    found: T,
    wanted: T,
) -> Result<(), Failed> {
    if found == wanted {
        Ok(())
    } else {
        Err(format!("{what}: {found:?} in place of {wanted:?}").into())
    }
}

/// Runs `body` with the floor of a stack of four margins.
fn above_a_floor(
    body: impl FnOnce(usize) -> Result<(), Failed> + Send + 'static,
) -> Result<(), Failed> {
    on_stack(4 * MARGIN_BYTES, || {
        let floor = replace_floor(EXHAUSTED);
        replace_floor(floor);
        body(floor).map_err(|failed| format!("{failed:?}"))
    })
    .map_err(|error| error.to_string())??;
    Ok(())
}

/// A walk that several siblings past the budget refuse gives the floor back when it
/// closes: the next check inside the budget passes, and so does a second walk.
fn a_walk_refused_by_two_siblings_gives_the_floor_back() -> Result<(), Failed> {
    fn visit(children: usize) -> usize {
        let _level = level();
        if walk_is_low("visit") {
            return 0;
        }
        1 + (0..children).map(|_| visit(0)).sum::<usize>()
    }
    above_a_floor(|floor| {
        for known in [false, true] {
            replace_context(Context::on_depth(1));
            if known {
                replace_floor(floor);
            }
            for children in 1..4 {
                same("the walk", walk(|| visit(children)), Err("visit"))?;
                let _level = level();
                same("the next check", check_margin(), Ok(()))?;
            }
            same("a walk of one leaf", walk(|| visit(0)), Ok(1))?;
        }
        Ok(())
    })
}

/// A budget admits no frame that a known floor refuses, whether a reserve took the stack
/// or the frame is below the floor. The answer is the same on every target.
fn a_budget_admits_nothing_below_a_known_floor() -> Result<(), Failed> {
    above_a_floor(|floor| {
        replace_context(Context::on_depth(100));
        replace_floor(floor);
        let _level = level();
        same("inside both bounds", check_margin(), Ok(()))?;
        for bytes in [8 * MARGIN_BYTES, usize::MAX] {
            let kept = reserve(bytes);
            same(
                "in a reserve",
                check_margin(),
                Err(MarginRefusal::Exhausted),
            )?;
            drop(kept);
            same("after the reserve", check_margin(), Ok(()))?;
        }
        replace_floor(stack_pointer() + 4096);
        same(
            "below the floor",
            check_margin(),
            Err(MarginRefusal::Exhausted),
        )?;
        same("below the floor", remaining(), 0)
    })
}

/// A reserve larger than the address range keeps what is there and gives back exactly
/// that, and one inside it keeps nothing and takes nothing away.
fn an_oversized_reserve_is_given_back_exactly() -> Result<(), Failed> {
    above_a_floor(|floor| {
        for bytes in [usize::MAX, EXHAUSTED - floor, EXHAUSTED - 1 - floor] {
            let outer = reserve(bytes);
            let kept = reserved();
            same("the outer reserve", outer.bytes(), kept)?;
            same("the outer reserve", kept, EXHAUSTED - 1 - floor)?;
            let inner = reserve(1);
            same("the inner reserve", inner.bytes(), 0)?;
            drop(inner);
            same("the total", reserved(), kept)?;
            same("under it", check_margin(), Err(MarginRefusal::Exhausted))?;
            drop(outer);
            same("the total", reserved(), 0)?;
            same("the floor", replace_floor(floor), floor)?;
            same("after it", check_margin(), Ok(()))?;
        }
        Ok(())
    })
}

/// A widening that would take the total past `usize::MAX` is refused and changes nothing,
/// its neighbour is kept, and the scope gives everything back.
fn a_widening_past_the_address_range_is_refused() -> Result<(), Failed> {
    above_a_floor(|floor| {
        let outer = reserve(usize::MAX);
        let kept = reserved();
        // Only a host that lowers the floor under an open scope leaves room to widen here.
        replace_floor(1);
        same(
            "past the range",
            widen(stack_pointer() - 2 * MARGIN_BYTES),
            false,
        )?;
        same("the total", reserved(), kept)?;
        same("the neighbour", widen(4096), true)?;
        same("the total", reserved(), kept + 4096)?;
        drop(outer);
        same("the total", reserved(), 0)?;
        replace_floor(floor);
        same("the check", check_margin(), Ok(()))
    })
}

/// A thread that the system cannot start is a typed error, and the closure does not run.
fn a_stack_larger_than_the_address_range_is_not_started() -> Result<(), Failed> {
    let mut ran = false;
    match on_stack_scoped(usize::MAX, || ran = true) {
        Err(StackError::Spawn(_)) if !ran => {}
        other => return Err(format!("not a failed start: {other:?}").into()),
    }
    match on_stack(usize::MAX, || ()) {
        Err(StackError::Spawn(_)) => Ok(()),
        other => Err(format!("not a failed start: {other:?}").into()),
    }
}

/// A panic in a scoped computation resumes on the caller with its own payload.
#[expect(
    clippy::expect_used,
    clippy::panic,
    reason = "the case is about a panic"
)]
fn a_scoped_panic_resumes_with_its_payload() -> Result<(), Failed> {
    let message = String::from("the borrowed computation failed");
    let caught = std::panic::catch_unwind(|| {
        on_stack_scoped(4 * MARGIN_BYTES, || -> () {
            std::panic::panic_any(message.clone())
        })
    })
    .expect_err("the panic resumes");
    match caught.downcast_ref::<String>() {
        Some(payload) if *payload == message => Ok(()),
        _ => Err("the resumed panic lost its payload".into()),
    }
}

fn main() -> ExitCode {
    let mut trials = vec![
        Trial::test("an_in_floor_request_runs", an_in_floor_request_runs),
        Trial::test(
            "a_scoped_in_floor_request_borrows_the_caller_s_locals",
            a_scoped_in_floor_request_borrows_the_caller_s_locals,
        ),
        Trial::test(
            "a_walk_refused_by_two_siblings_gives_the_floor_back",
            a_walk_refused_by_two_siblings_gives_the_floor_back,
        ),
        Trial::test(
            "a_budget_admits_nothing_below_a_known_floor",
            a_budget_admits_nothing_below_a_known_floor,
        ),
        Trial::test(
            "an_oversized_reserve_is_given_back_exactly",
            an_oversized_reserve_is_given_back_exactly,
        ),
        Trial::test(
            "a_widening_past_the_address_range_is_refused",
            a_widening_past_the_address_range_is_refused,
        ),
    ];
    if cfg!(target_arch = "wasm32") {
        trials.push(Trial::test(
            "an_over_floor_request_is_refused",
            an_over_floor_request_is_refused,
        ));
        trials.push(Trial::test(
            "an_over_floor_scoped_request_is_refused",
            an_over_floor_scoped_request_is_refused,
        ));
    } else {
        // `wasm32-unknown-unknown` aborts on a panic, so there is nothing to resume.
        trials.push(Trial::test(
            "a_scoped_panic_resumes_with_its_payload",
            a_scoped_panic_resumes_with_its_payload,
        ));
        trials.push(Trial::test(
            "a_stack_larger_than_the_address_range_is_not_started",
            a_stack_larger_than_the_address_range_is_not_started,
        ));
    }
    harness::main(trials)
}
