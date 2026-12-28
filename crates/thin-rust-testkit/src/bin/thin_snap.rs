// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Explicit native review of testkit snapshots.
#![forbid(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
mod review;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<std::process::ExitCode, Box<dyn std::error::Error>> {
    review::run()
}

#[cfg(target_arch = "wasm32")]
fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}
