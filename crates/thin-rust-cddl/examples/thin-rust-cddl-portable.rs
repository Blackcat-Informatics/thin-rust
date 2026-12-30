// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check a named record with a bounded integer and an optional repeated tail.
#![forbid(unsafe_code)]
use thin_rust_cbor_core::{Fixed, Options};
use thin_rust_cddl::{Limits, Schema};
fn main() -> Result<(), thin_rust_cddl::CompileError> {
    let schema = Schema::compile(
        "id = 1..23 record = { 0: id, ? 1: [* tstr] }",
        Limits::default(),
    )?;
    assert!(
        schema
            .validate::<Fixed>(
                "record",
                &[0xa2, 1, 0x81, 0x61, b'x', 0, 7],
                Options::default()
            )
            .is_ok()
    );
    assert!(
        schema
            .validate::<Fixed>("record", &[0xa1, 0, 0], Options::default())
            .is_err()
    );
    assert!(Schema::compile("bad = int / uint", Limits::default()).is_err());
    Ok(())
}
