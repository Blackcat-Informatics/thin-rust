// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Visit every field of an error, then stop a second visit at one field.

#![forbid(unsafe_code)]

use core::convert::Infallible;

use thin_rust_error::{
    ControlledVisitor, ErrorValue, ErrorVisitor, Flow, Inspection, StructuredError, inspect,
};

enum Refusal<'input> {
    TooLong {
        name: &'input str,
        length: usize,
        limit: usize,
    },
}

impl core::fmt::Display for Refusal<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let Self::TooLong {
            name,
            length,
            limit,
        } = self;
        write!(f, "{name} — {length} exceeds {limit}")
    }
}

impl StructuredError for Refusal<'_> {
    thin_rust_error::error_visit! {
        TooLong { name, length, limit } => "example.too-long" {
            "name" => Text(name),
            "length" => ByteCount(*length as u128),
            "limit" => ByteCount(*limit as u128),
        },
    }
}

/// Keeps the code and each field without copying a payload.
#[derive(Default)]
struct Complete<'error> {
    code: &'static str,
    name: Option<&'error str>,
    counts: [u128; 2],
    seen: usize,
}

impl<'error> ErrorVisitor<'error> for Complete<'error> {
    fn variant(&mut self, code: &'static str) {
        self.code = code;
    }

    fn value(&mut self, _: Option<&'static str>, value: ErrorValue<'error>) {
        match value {
            ErrorValue::Text(text) => self.name = Some(text),
            ErrorValue::ByteCount(count) => {
                self.counts[self.seen % 2] = count;
                self.seen += 1;
            }
            _ => {}
        }
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {}
    fn end_list(&mut self) {}
    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}
    fn end_record(&mut self) {}
}

/// Stops at the first byte count and reports how many fields came before it.
#[derive(Default)]
struct UntilCount {
    before: usize,
}

impl<'error> ControlledVisitor<'error> for UntilCount {
    type Failure = Infallible;

    fn variant(&mut self, _: &'static str) -> Result<Flow, Infallible> {
        Ok(Flow::Continue)
    }

    fn value(
        &mut self,
        _: Option<&'static str>,
        value: ErrorValue<'error>,
    ) -> Result<Flow, Infallible> {
        if matches!(value, ErrorValue::ByteCount(_)) {
            return Ok(Flow::Stop);
        }
        self.before += 1;
        Ok(Flow::Continue)
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) -> Result<Flow, Infallible> {
        Ok(Flow::Skip)
    }

    fn end_list(&mut self) -> Result<Flow, Infallible> {
        Ok(Flow::Continue)
    }

    fn begin_record(
        &mut self,
        _: Option<&'static str>,
        _: &'static str,
    ) -> Result<Flow, Infallible> {
        Ok(Flow::Skip)
    }

    fn end_record(&mut self) -> Result<Flow, Infallible> {
        Ok(Flow::Continue)
    }
}

fn main() {
    let input = String::from("label");
    let error = Refusal::TooLong {
        name: &input,
        length: 5,
        limit: 4,
    };

    let mut complete = Complete::default();
    let mut storage = [0; 8];
    let Ok(report) = thin_rust_error::render_into(&error, &mut storage) else {
        unreachable!()
    };
    assert_eq!(report.message, "label ");
    assert!(report.truncated);
    report.error.visit(&mut complete);
    assert_eq!(complete.code, "example.too-long");
    assert!(
        complete
            .name
            .is_some_and(|name| core::ptr::eq(name, input.as_str()))
    );
    assert_eq!(complete.counts, [5, 4]);

    let mut until = UntilCount::default();
    assert_eq!(inspect(&error, &mut until), Ok(Inspection::Stopped));
    assert_eq!(until.before, 1);
}
