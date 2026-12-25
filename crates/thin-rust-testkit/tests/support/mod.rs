// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What several suites need to check a panic. A panic ends a module on
//! WebAssembly, so these cases run on a native host alone.

#![expect(clippy::expect_used, reason = "a case fails by a panic")]
use std::panic::{self, AssertUnwindSafe};

/// The text that `run` panics with.
///
/// # Panics
///
/// When `run` returns, or panics with something other than text.
pub(crate) fn panic_text(run: impl FnOnce()) -> String {
    let payload = panic::catch_unwind(AssertUnwindSafe(run)).expect_err("a panic");
    match payload.downcast::<String>() {
        Ok(text) => *text,
        Err(payload) => (*payload.downcast::<&str>().expect("a text")).to_owned(),
    }
}
