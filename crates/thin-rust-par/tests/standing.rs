// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The contract of a pool with standing threads, which the kernel module serves.

#![forbid(unsafe_code)]
#![cfg(not(target_family = "wasm"))]
#![expect(
    clippy::expect_used,
    reason = "a test reports a broken precondition by a panic"
)]

mod cases;

use thin_rust_par::{Pool, PoolBuilder};

const fn builder(threads: usize) -> PoolBuilder {
    Pool::builder(threads)
}
