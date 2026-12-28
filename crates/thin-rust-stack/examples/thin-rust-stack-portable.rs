// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Walk a chain to its end within the budget of the stack, and refuse an endless one on
//! every target: by a count of levels, and at the margin of a stack of a stated size.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_stack::{
    Context, MARGIN_BYTES, MarginRefusal, StackError, check_margin, level, on_stack,
    on_stack_scoped, remaining, replace_context, walk, walk_is_low,
};

/// What one level keeps on the stack. WebAssembly has two stacks: the one that is measured
/// holds this buffer, and the engine's own holds the calls. A level that kept nothing here
/// would fill the second one first, and only a count of levels bounds that.
type Frame = [u8; 1024];

/// The levels below this one, up to `end`.
fn height(at: u64, end: u64) -> Result<u64, MarginRefusal> {
    let _level = level();
    check_margin()?;
    if at == end {
        return Ok(0);
    }
    let frame: Frame = [0; 1024];
    black_box(&frame);
    let below = height(at + 1, end)?;
    black_box(&frame);
    Ok(1 + below)
}

/// The same recursion without a way to return an error: a refused level answers 0, and the
/// scope around the walk discards the sum.
fn sum(at: u64, end: u64) -> u64 {
    if at == end || walk_is_low("sum") {
        return 0;
    }
    let frame: Frame = [0; 1024];
    black_box(&frame);
    let below = sum(at + 1, end);
    black_box(&frame);
    at + below
}

fn main() -> Result<(), StackError> {
    // Forty levels and no more, also on a thread whose floor is unknown.
    let caller = replace_context(Context::on_depth(40));
    assert_eq!(height(1, 40), Ok(39));
    assert_eq!(height(0, u64::MAX), Err(MarginRefusal::Exhausted));
    assert_eq!(height(1, 40), Ok(39));
    replace_context(caller);

    // The rest runs on stacks of a stated size, whose floor is known on every target.
    let bytes = 4 * MARGIN_BYTES;
    let ends = [40, u64::MAX];
    let measured = on_stack_scoped(bytes, || {
        assert!(remaining() <= bytes);
        ends.map(|end| (height(0, end), walk(|| sum(0, end))))
    })?;
    assert_eq!(measured[0], (Ok(40), Ok(780)));
    assert_eq!(
        measured[1],
        (Err(MarginRefusal::Exhausted), Err("sum")),
        "an endless recursion ends in a refusal"
    );

    // WebAssembly has one stack and refuses more than is left of it.
    if cfg!(target_arch = "wasm32") {
        assert!(matches!(
            on_stack(usize::MAX, || ()),
            Err(StackError::ExceedsFloor {
                requested: usize::MAX,
                ..
            })
        ));
    }
    Ok(())
}
