// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! `on_stack` on every target, through one runner.
//!
//! The target is `harness = false` and hands its named cases to
//! `thin_rust_testkit::harness`, so they run natively under `cargo test` and on
//! `wasm32-unknown-unknown` in Node:
//!
//! ```text
//! CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node $PWD/tools/wasm-test-runner.mjs" \
//!     cargo test -p thin-rust-stack --target wasm32-unknown-unknown --test on_stack
//! ```
//!
//! On `wasm32` there is no second thread, so `on_stack` runs its computation inline
//! against the shadow stack's floor: a request larger than what is left above it is
//! refused, typed, and its neighbour inside the floor runs on a stack of the size asked
//! for. Natively every request of `on_stack` and `on_stack_scoped` gets a thread of its
//! own and none is refused, and `on_stack_local` runs on a mapped stack on the calling
//! thread where the crate has the switch.

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;

use thin_rust_stack::{
    Context, EXHAUSTED, MARGIN_BYTES, MarginRefusal, StackError, check_margin, is_low, level,
    on_stack, on_stack_local, on_stack_scoped, remaining, replace_context, replace_floor, reserve,
    reserved, stack_pointer, walk, walk_is_low, widen,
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

/// Whether `on_stack_local` runs its computation on this target: inline on `wasm32`, and
/// on a mapped stack where the crate has the switch.
const LOCAL_RUNS: bool = cfg!(any(
    target_arch = "wasm32",
    all(
        target_os = "linux",
        target_env = "gnu",
        target_pointer_width = "64",
        any(
            target_arch = "x86_64",
            all(target_arch = "aarch64", target_endian = "little")
        )
    ),
    all(target_os = "macos", target_arch = "aarch64")
));

/// A computation that is not `Send` runs on the calling thread: it changes a local of the
/// caller, returns an `Rc`, and leaves the caller its own context. A target without the
/// switch refuses with the typed error and runs nothing.
fn a_local_request_runs_a_computation_that_is_not_send() -> Result<(), Failed> {
    const BYTES: usize = 4 * MARGIN_BYTES;
    let kept = Rc::new(Cell::new(1_u32));
    let mut seen = 0_u32;
    let before = remaining();
    let outcome = on_stack_local(BYTES, || {
        seen = kept.get();
        kept.set(2);
        (Rc::clone(&kept), remaining())
    });
    if !LOCAL_RUNS {
        return match outcome {
            Err(StackError::Unsupported) if seen == 0 && kept.get() == 1 => Ok(()),
            other => Err(format!("not a typed refusal: {:?}", other.map(|(_, left)| left)).into()),
        };
    }
    let (shared, left) = outcome.map_err(|error| error.to_string())?;
    same("the value read", seen, 1)?;
    same("the value written", shared.get(), 2)?;
    same("the owners", Rc::strong_count(&kept), 2)?;
    // The stack is the size asked for, rounded up to a page of at most 64 KiB.
    if left + MARGIN_BYTES < BYTES || left > BYTES + (1 << 16) {
        return Err(format!("{left} bytes left on a {BYTES}-byte stack").into());
    }
    if remaining().abs_diff(before) > MARGIN_BYTES {
        return Err("the caller did not get its context back".into());
    }
    Ok(())
}

/// Levels of a guarded recursion: the count for a finite one, the refusal for an
/// endless one.
fn height(levels: u64) -> Result<u64, MarginRefusal> {
    check_margin()?;
    if levels == 0 {
        return Ok(0);
    }
    Ok(height(levels - 1)? + 1)
}

/// The local form gives what the thread form gives for a computation that both can run:
/// the same count for a finite recursion and the same refusal for an endless one.
fn a_local_request_gives_what_the_thread_form_gives() -> Result<(), Failed> {
    const BYTES: usize = 4 * MARGIN_BYTES;
    for levels in [10, u64::MAX] {
        let thread =
            on_stack_scoped(BYTES, || height(levels)).map_err(|error| error.to_string())?;
        let local = on_stack_local(BYTES, || height(levels)).map_err(|error| error.to_string())?;
        same("the answer of the local form", local, thread)?;
    }
    same(
        "the refusal of an endless recursion",
        on_stack_local(BYTES, || height(u64::MAX)).map_err(|error| error.to_string())?,
        Err(MarginRefusal::Exhausted),
    )
}

thread_local! {
    /// A value of the calling thread, which a computation on another thread cannot see.
    static MARK: Cell<u32> = const { Cell::new(0) };
}

/// The computation sees the thread-local values of its caller, in both directions.
fn a_local_request_sees_the_thread_local_values_of_its_caller() -> Result<(), Failed> {
    MARK.set(7);
    let read =
        on_stack_local(4 * MARGIN_BYTES, || MARK.replace(9)).map_err(|error| error.to_string())?;
    same("the value read inside", read, 7)?;
    same("the value left for the caller", MARK.get(), 9)
}

/// Frames of one kibibyte each until the stack pointer is at or below `until`.
fn descend(until: usize) -> usize {
    let pad = std::hint::black_box([0_u8; 1024]);
    if stack_pointer() > until {
        descend(until) + usize::from(pad[0]) + 1
    } else {
        0
    }
}

/// A thread with a small stack recurses through sixteen mebibytes on a segment of
/// thirty-two, and the checks inside measure the segment.
fn a_local_request_recurses_deeper_than_the_stack_of_its_thread() -> Result<(), Failed> {
    const THREAD: usize = 256 * 1024;
    const SEGMENT: usize = 32 * 1024 * 1024;
    const DEPTH: usize = 16 * 1024 * 1024;
    let (left, frames, low) = on_stack(THREAD, || {
        on_stack_local(SEGMENT, || {
            let left = remaining();
            let frames = descend(stack_pointer() - DEPTH);
            (left, frames, is_low())
        })
    })
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())?;
    if left + MARGIN_BYTES < SEGMENT || left > SEGMENT + (1 << 16) {
        return Err(format!("{left} bytes left on a {SEGMENT}-byte segment").into());
    }
    if frames == 0 || frames > DEPTH / 1024 {
        return Err(format!("{frames} frames for {DEPTH} bytes").into());
    }
    same("low after the recursion returned", low, false)
}

/// A stack that cannot exist is a typed error, and the computation does not run.
fn a_local_stack_larger_than_the_address_range_is_refused() -> Result<(), Failed> {
    /// More than the address range of a process holds on any target with the switch,
    /// and a size that the crate still passes to the system.
    const VAST: usize = 1 << (usize::BITS - 4);
    let mut ran = false;
    match on_stack_local(usize::MAX, || ran = true) {
        Err(StackError::TooLarge {
            requested: usize::MAX,
        }) => {}
        other => return Err(format!("not refused as too large: {other:?}").into()),
    }
    match on_stack_local(VAST, || ran = true) {
        Err(StackError::Map {
            requested: VAST, ..
        }) => {}
        other => return Err(format!("not refused by the system: {other:?}").into()),
    }
    same("the computation ran", ran, false)
}

/// A panic in a local computation resumes on the caller with its own payload, and the
/// caller has its context back.
#[expect(
    clippy::expect_used,
    clippy::panic,
    reason = "the case is about a panic"
)]
fn a_local_panic_resumes_with_its_payload() -> Result<(), Failed> {
    let message = String::from("the local computation failed");
    let before = remaining();
    let caught = std::panic::catch_unwind(|| {
        on_stack_local(4 * MARGIN_BYTES, || -> () {
            std::panic::panic_any(message.clone())
        })
    })
    .expect_err("the panic resumes");
    if remaining().abs_diff(before) > MARGIN_BYTES {
        return Err("the caller did not get its context back".into());
    }
    match caught.downcast_ref::<String>() {
        Some(payload) if *payload == message => Ok(()),
        _ => Err("the resumed panic lost its payload".into()),
    }
}

/// The page below a local stack is inaccessible: the map of the process lists a range
/// without access that ends where the stack begins.
#[cfg(target_os = "linux")]
fn the_page_below_a_local_stack_is_inaccessible() -> Result<(), Failed> {
    let (floor, map) = on_stack_local(4 * MARGIN_BYTES, || {
        let floor = replace_floor(0);
        replace_floor(floor);
        (floor, std::fs::read_to_string("/proc/self/maps"))
    })
    .map_err(|error| error.to_string())?;
    let map = map.map_err(|error| error.to_string())?;
    let end = format!("-{floor:x}");
    let guarded = map.lines().any(|line| {
        let mut fields = line.split(' ');
        let range = fields.next().is_some_and(|range| range.ends_with(&end));
        range
            && fields
                .next()
                .is_some_and(|access| access.starts_with("---"))
    });
    if guarded {
        Ok(())
    } else {
        Err(format!("no range without access ends at {floor:x}").into())
    }
}

/// The variable that makes this program overflow a local stack in place of its cases.
#[cfg(all(unix, not(target_os = "linux")))]
const OVERFLOW: &str = "THIN_RUST_STACK_OVERFLOW";

/// Recurses, with no check, until one frame lies in the page below a local stack, and no
/// further. That page belongs to the mapping of the stack, so a page that was left
/// writable takes the frame, and the program returns.
#[cfg(all(unix, not(target_os = "linux")))]
fn overflow_a_local_stack() -> ExitCode {
    let ran = on_stack_local(4 * MARGIN_BYTES, || {
        let floor = replace_floor(0);
        replace_floor(floor);
        descend(floor - 1024)
    });
    std::hint::black_box(ran.is_ok());
    ExitCode::SUCCESS
}

/// A frame in the page below a local stack ends the process by a signal: the page is
/// inaccessible. The process is this program, started with [`OVERFLOW`] set. Linux has
/// the case that reads the map of the process, which leaves no record of a crash.
#[cfg(all(unix, not(target_os = "linux")))]
fn an_overflow_of_a_local_stack_is_a_fault() -> Result<(), Failed> {
    use std::os::unix::process::ExitStatusExt;

    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let status = std::process::Command::new(program)
        .env(OVERFLOW, "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|error| error.to_string())?;
    match status.signal() {
        Some(_) => Ok(()),
        None => Err(format!("the overflow ended without a signal: {status}").into()),
    }
}

/// Each call releases its stack: the calls map 292 TiB in total, and the address range of
/// a process holds at most 256 TiB on the targets with the switch.
fn a_local_stack_is_released_before_the_call_returns() -> Result<(), Failed> {
    const CALLS: u32 = 300_000;
    const BYTES: usize = 1024 * 1024 * 1024;
    for call in 0..CALLS {
        let ran =
            on_stack_local(BYTES, || call).map_err(|error| format!("call {call}: {error}"))?;
        same("the value of the call", ran, call)?;
    }
    Ok(())
}

/// Calls `f` below `depth` frames of this function.
#[inline(never)]
fn nested(depth: usize, f: &dyn Fn() -> usize) -> usize {
    if depth == 0 {
        f()
    } else {
        // The value passes through `black_box` after the call, so the call is not the
        // last act of the frame and the frame stays.
        std::hint::black_box(nested(depth - 1, f))
    }
}

/// A walk of the frames from the new stack reaches the frames of the caller: below forty
/// frames of the caller, it counts more than forty.
fn a_backtrace_on_a_local_stack_reaches_the_caller() -> Result<(), Failed> {
    const DEPTH: usize = 40;
    let frames = nested(DEPTH, &|| {
        on_stack_local(64 * MARGIN_BYTES, || {
            let trace = std::backtrace::Backtrace::force_capture().to_string();
            trace
                .lines()
                .filter(|line| {
                    line.trim_start()
                        .split_once(": ")
                        .is_some_and(|(index, _)| index.parse::<usize>().is_ok())
                })
                .count()
        })
        .unwrap_or(0)
    });
    if frames > DEPTH {
        Ok(())
    } else {
        Err(format!("the walk counted {frames} frames below {DEPTH} of the caller").into())
    }
}

/// A reserve or a level closes only in the context that opened it. One returned from a
/// local stack leaves the reserve and the levels of the caller whole, also where the
/// closure installed a context of its own, and one the caller moved in stays open for
/// the caller.
fn a_guard_that_crosses_a_local_stack_closes_in_its_own_context() -> Result<(), Failed> {
    const BYTES: usize = 4 * MARGIN_BYTES;
    // The outer stack gives the case a context that ends with it.
    let reserves = on_stack_local(2 * BYTES, || {
        let outer = reserve(4096);
        let returned = on_stack_local(BYTES, || reserve(8192));
        let with_both = reserved();
        drop(returned);
        let after_returned = reserved();
        let budgeted = on_stack_local(BYTES, || {
            let stack = replace_context(Context::on_depth(8));
            let kept = reserve(8192);
            replace_context(stack);
            kept
        });
        drop(budgeted);
        let after_budgeted = reserved();
        let moved = reserve(1024);
        let inside = on_stack_local(BYTES, move || {
            drop(moved);
            reserved()
        });
        let after_moved = reserved();
        drop(outer);
        (
            with_both,
            after_returned,
            after_budgeted,
            inside.ok(),
            after_moved,
            reserved(),
        )
    })
    .map_err(|error| error.to_string())?;
    if reserves != (4096, 4096, 4096, Some(0), 5120, 1024) {
        return Err(format!("reserves: {reserves:?}").into());
    }

    let caller = replace_context(Context::on_depth(1));
    let first = level();
    let returned = on_stack_local(BYTES, level);
    drop(returned);
    let second = level();
    let low = is_low();
    drop(second);
    drop(first);
    replace_context(caller);
    if !low {
        return Err("a level from a local stack closed a level of the caller".into());
    }
    Ok(())
}

/// The cases of `on_stack_local` that this target runs.
fn local_trials(trials: &mut Vec<Trial>) {
    trials.push(Trial::test(
        "a_local_request_runs_a_computation_that_is_not_send",
        a_local_request_runs_a_computation_that_is_not_send,
    ));
    if LOCAL_RUNS {
        trials.push(Trial::test(
            "a_local_request_gives_what_the_thread_form_gives",
            a_local_request_gives_what_the_thread_form_gives,
        ));
        trials.push(Trial::test(
            "a_guard_that_crosses_a_local_stack_closes_in_its_own_context",
            a_guard_that_crosses_a_local_stack_closes_in_its_own_context,
        ));
    }
    if cfg!(not(target_arch = "wasm32")) && LOCAL_RUNS {
        trials.push(Trial::test(
            "a_local_request_sees_the_thread_local_values_of_its_caller",
            a_local_request_sees_the_thread_local_values_of_its_caller,
        ));
        trials.push(Trial::test(
            "a_local_request_recurses_deeper_than_the_stack_of_its_thread",
            a_local_request_recurses_deeper_than_the_stack_of_its_thread,
        ));
        trials.push(Trial::test(
            "a_local_stack_larger_than_the_address_range_is_refused",
            a_local_stack_larger_than_the_address_range_is_refused,
        ));
        trials.push(Trial::test(
            "a_local_panic_resumes_with_its_payload",
            a_local_panic_resumes_with_its_payload,
        ));
        trials.push(Trial::test(
            "a_backtrace_on_a_local_stack_reaches_the_caller",
            a_backtrace_on_a_local_stack_reaches_the_caller,
        ));
        trials.push(Trial::test(
            "a_local_stack_is_released_before_the_call_returns",
            a_local_stack_is_released_before_the_call_returns,
        ));
        #[cfg(target_os = "linux")]
        trials.push(Trial::test(
            "the_page_below_a_local_stack_is_inaccessible",
            the_page_below_a_local_stack_is_inaccessible,
        ));
        #[cfg(all(unix, not(target_os = "linux")))]
        trials.push(Trial::test(
            "an_overflow_of_a_local_stack_is_a_fault",
            an_overflow_of_a_local_stack_is_a_fault,
        ));
    }
}

fn main() -> ExitCode {
    #[cfg(all(unix, not(target_os = "linux")))]
    if LOCAL_RUNS && std::env::var_os(OVERFLOW).is_some() {
        return overflow_a_local_stack();
    }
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
    local_trials(&mut trials);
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
