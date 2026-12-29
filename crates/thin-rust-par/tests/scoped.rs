// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The contract of a pool with scoped threads, the safe base path.

#![forbid(unsafe_code)]
#![cfg(not(target_family = "wasm"))]
#![expect(
    clippy::expect_used,
    reason = "a test reports a broken precondition by a panic"
)]

mod cases;

use thin_rust_par::{Pool, PoolBuilder};

const fn builder(threads: usize) -> PoolBuilder {
    Pool::builder(threads).scoped()
}
