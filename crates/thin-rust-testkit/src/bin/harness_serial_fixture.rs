// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Child-process fixture for enforced serial selection and reporting.

#![forbid(unsafe_code)]
#![expect(clippy::panic, reason = "a case fails by a panic")]

use thin_rust_testkit::harness::{self, Trial};

fn main() -> std::process::ExitCode {
    harness::serial_main([
        Trial::test("alpha_passes", || Ok(())),
        #[cfg(target_arch = "wasm32")]
        Trial::test("earlier_error", || {
            let inner = harness::Arguments {
                show_output: true,
                ..harness::Arguments::default()
            };
            harness::run(
                &inner,
                vec![Trial::test("inner_pass", || Ok(()))],
                &mut std::io::sink(),
            )?;
            Err("first message".into())
        }),
        Trial::test("delta_panics", || panic!("the planted serial failure")),
        Trial::test("epsilon_is_ignored", || panic!("ignored case ran")).with_ignored_flag(true),
    ])
}
