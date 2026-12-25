// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Inspection of the error and evidence values of `core`.

use crate::{ErrorValue, ErrorVisitor, StructuredError};

impl StructuredError for core::convert::Infallible {
    fn visit<'error>(&'error self, _visitor: &mut dyn ErrorVisitor<'error>) {
        // Generic query errors can name Infallible without ever carrying one.
        // Do not dereference an uninhabited reference to implement that bound.
        unreachable!("an Infallible error has no value to inspect")
    }
}

impl StructuredError for core::fmt::Error {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("std-format");
    }
}

impl StructuredError for core::num::TryFromIntError {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        // The standard error has no payload; the native producer retains the
        // source value and destination limit alongside this original cause.
        visitor.variant("integer-conversion-range");
    }
}

impl StructuredError for core::num::IntErrorKind {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        let name = match self {
            Self::Empty => Some("empty"),
            Self::InvalidDigit => Some("invalid-digit"),
            Self::PosOverflow => Some("positive-overflow"),
            Self::NegOverflow => Some("negative-overflow"),
            Self::Zero => Some("zero"),
            _ => None,
        };
        visitor.variant("std-integer-kind");
        visitor.value(
            Some("name"),
            name.map_or(ErrorValue::Absent, ErrorValue::Code),
        );
        // As for ErrorKind, retain unlisted external unit categories without
        // formatting them or confusing them with a known category.
        visitor.value(
            Some("native_discriminant"),
            ErrorValue::Unsigned(*self as u128),
        );
    }
}

impl StructuredError for core::num::ParseIntError {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("std-integer-parse");
        visitor.value(Some("kind"), ErrorValue::Cause(self.kind()));
    }
}

impl StructuredError for core::num::ParseFloatError {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        // The standard error exposes no kind; its identity is the variant.
        visitor.variant("std-float-parse");
    }
}

impl StructuredError for core::str::ParseBoolError {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("std-bool-parse");
    }
}

impl StructuredError for core::str::Utf8Error {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("std-utf8");
        visitor.value(
            Some("valid_up_to"),
            ErrorValue::ByteCount(self.valid_up_to() as u128),
        );
        visitor.value(
            Some("error_len"),
            self.error_len()
                .map_or(ErrorValue::Absent, |len| ErrorValue::ByteCount(len as u128)),
        );
    }
}

impl StructuredError for () {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("unit");
    }
}

// Native views use these scalar counters as their original evidence. The
// consumer sees the exact count rather than needing a wrapper or a downcast.
macro_rules! unsigned_evidence {
    ($($integer:ty => $widen:expr),* $(,)?) => {$ (
        impl StructuredError for $integer {
            fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
                visitor.variant("unsigned-evidence");
                visitor.value(Some("value"), ErrorValue::Unsigned(($widen)(*self)));
            }
        }
    )*};
}
unsigned_evidence!(u32 => u128::from, usize => |value: usize| value as u128);

impl StructuredError for str {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("text-value");
        visitor.value(Some("text"), ErrorValue::Text(self));
    }
}

impl<First: StructuredError, Second: StructuredError> StructuredError for (First, Second) {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        let (first, second) = self;
        visitor.variant("pair");
        visitor.value(Some("first"), ErrorValue::Record(first));
        visitor.value(Some("second"), ErrorValue::Record(second));
    }
}

impl<T: StructuredError + ?Sized> StructuredError for &T {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        T::visit(*self, visitor);
    }
}
