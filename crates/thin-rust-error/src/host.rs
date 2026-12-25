// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Inspection of the values that need the standard library.

use std::string::String;

use crate::{ErrorValue, ErrorVisitor, StructuredError};

impl StructuredError for std::collections::TryReserveError {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        // The stable API exposes no kind or allocator layout fields. Producers
        // retain this original source and report their requested size alongside it.
        visitor.variant("std-try-reserve");
    }
}

impl StructuredError for std::time::SystemTimeError {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("std-system-time");
        let duration = self.duration();
        visitor.value(
            Some("seconds"),
            ErrorValue::Unsigned(u128::from(duration.as_secs())),
        );
        visitor.value(
            Some("nanoseconds"),
            ErrorValue::Unsigned(u128::from(duration.subsec_nanos())),
        );
    }
}

impl StructuredError for String {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        self.as_str().visit(visitor);
    }
}
