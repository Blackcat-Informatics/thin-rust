// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A `Debug` from listed fields prints those and the marker, and asks nothing
//! of a field it leaves out.

#![forbid(unsafe_code)]

use core::fmt::Debug;

use thin_rust_error::{ErrorValue, debug_non_exhaustive};

struct Plain {
    shown: u8,
    also: &'static str,
    hidden: fn() -> u8,
}

// The list gives the order.
debug_non_exhaustive!(Plain { also, shown });

struct Borrowing<'input> {
    text: &'input str,
    secret: &'input [u8],
}

debug_non_exhaustive!(['input] Borrowing<'input> { text });

struct Generic<T, F, const N: usize> {
    values: [T; N],
    run: F,
}

debug_non_exhaustive!(
    /// The closure has no `Debug`, and no bound asks for one.
    #[inline]
    [T: Debug, F, const N: usize] Generic<T, F, N> { values }
);

struct Closed(u8);

debug_non_exhaustive!(Closed {});

#[test]
fn a_plain_type_prints_the_listed_fields_and_the_marker() {
    let plain = Plain {
        shown: 1,
        also: "x",
        hidden: || 7,
    };
    assert_eq!(format!("{plain:?}"), r#"Plain { also: "x", shown: 1, .. }"#);
    assert_eq!(
        format!("{plain:#?}"),
        "Plain {\n    also: \"x\",\n    shown: 1,\n    ..\n}"
    );
    assert_eq!((plain.hidden)(), 7);
}

#[test]
fn a_type_with_a_lifetime_prints_what_it_borrows() {
    let text = String::from("label");
    let borrowing = Borrowing {
        text: &text,
        secret: b"key",
    };
    assert_eq!(
        format!("{borrowing:?}"),
        r#"Borrowing { text: "label", .. }"#
    );
    assert_eq!(borrowing.secret, b"key");
}

#[test]
fn a_type_with_arguments_needs_debug_of_the_listed_fields_alone() {
    let generic = Generic {
        values: [1_u8, 2],
        run: |x: u8| x + 1,
    };
    assert_eq!(format!("{generic:?}"), "Generic { values: [1, 2], .. }");
    assert_eq!((generic.run)(1), 2);
}

#[test]
fn a_type_with_no_listed_field_prints_its_name_and_the_marker() {
    let closed = Closed(5);
    assert_eq!(format!("{closed:?}"), "Closed { .. }");
    assert_eq!(closed.0, 5);
    // The crate's own field value, an enum, keeps its payload out this way.
    let value = ErrorValue::Text("payload");
    assert_eq!(format!("{value:?}"), "ErrorValue { .. }");
}
