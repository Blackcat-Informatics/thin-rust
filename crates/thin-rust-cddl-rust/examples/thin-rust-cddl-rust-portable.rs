// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Compile the emitted model and compare the decoder with the schema.
#![forbid(unsafe_code)]
use thin_rust_cbor_core::{Fixed, Options};
use thin_rust_cbor_typed::{from_slice, to_slice};
use thin_rust_cddl::{Limits, Schema};
use thin_rust_cddl_rust::generate;

/// The public model emitted by the build tool.
pub mod generated {
    include!("model/record.rs");
}

fn main() -> Result<(), thin_rust_cddl::CompileError> {
    let schema = Schema::compile("record = { 0: 1..23, 1: tstr }", Limits::default())?;
    let mut code = String::new();
    assert_eq!(generate(&schema, "record", "Record", &mut code), Ok(()));
    assert!(include_str!("model/record.rs").ends_with(&code));
    for value in [0, 1, 23, 24] {
        let input = [0xa2, 0, 24, value, 1, 0x61, b'a'];
        let accepted = schema
            .validate::<Fixed>("record", &input, Options::default())
            .is_ok();
        let model = from_slice::<generated::Record<'_>>(&input, Options::default());
        assert_eq!(accepted, (1..=23).contains(&value));
        assert_eq!(model.is_ok(), accepted);
        if let Ok(record) = model {
            let mut out = [0; 6];
            assert_eq!(to_slice(&record, &mut out, Options::default()), Ok(6));
            assert_eq!(out, [0xa2, 0, value, 1, 0x61, b'a']);
        }
    }
    Ok(())
}
