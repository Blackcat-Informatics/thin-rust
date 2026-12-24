// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Conversion into an error variant: the source moves in once and stays
//! reachable with its type.

#![forbid(unsafe_code)]

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, PartialEq, Eq)]
enum Wrapped {
    Int(core::num::ParseIntError),
    Text(String),
}

thin_rust_error::variant_from!(Wrapped {
    Int(core::num::ParseIntError),
    Text(String),
});

#[derive(Debug, PartialEq, Eq)]
enum Rendered {
    Message(String),
}

thin_rust_error::variant_from!(Rendered {
    Message(core::num::ParseIntError, core::fmt::Error) as ToString::to_string
});

#[derive(Debug, PartialEq, Eq)]
enum GenericWrapped<T> {
    Value(T),
}

thin_rust_error::variant_from!(impl<T> GenericWrapped<T> {
    Value(T),
});

#[derive(Debug, PartialEq, Eq)]
enum GenericError<E, V> {
    Operational(E, V),
    Parse(core::num::ParseIntError),
    Utf8(core::str::Utf8Error),
}

thin_rust_error::variant_from!(impl<E, V> GenericError<E, V> {
    Parse(core::num::ParseIntError),
    Utf8(core::str::Utf8Error),
});

#[derive(Debug, PartialEq, Eq)]
struct GenericSource<T>(T);

impl<T> core::fmt::Display for GenericSource<T> {
    /// Render without inspecting `T`, so the conversion test can detect an
    /// unintended trait bound on an otherwise opaque generic parameter.
    fn fmt(&self, output: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        output.write_str("generic source")
    }
}

#[derive(Debug, PartialEq, Eq)]
enum GenericRendered<E> {
    Operational(E),
    Message(String),
}

thin_rust_error::variant_from!(impl<E> GenericRendered<E> {
    Message(core::num::ParseIntError, core::fmt::Error, GenericSource<E>) as ToString::to_string
});

struct Opaque;

#[test]
fn variant_from_wraps_the_source() {
    let error = "z".parse::<u8>().unwrap_err();
    assert_eq!(Wrapped::from(error.clone()), Wrapped::Int(error));
    assert_eq!(Wrapped::from("t".to_owned()), Wrapped::Text("t".to_owned()));
}

#[test]
fn variant_from_renders_each_grouped_source() {
    let error = "z".parse::<u8>().unwrap_err();
    assert_eq!(
        Rendered::from(error.clone()),
        Rendered::Message(error.to_string())
    );
    assert_eq!(
        Rendered::from(core::fmt::Error),
        Rendered::Message(core::fmt::Error.to_string())
    );
}

/// A generic wrapping conversion moves its source without cloning the owner.
#[test]
fn variant_from_wraps_a_generic_source_without_cloning() {
    let source = Arc::new(String::from("owned source"));
    let witness = Arc::clone(&source);
    let GenericWrapped::Value(wrapped) = GenericWrapped::from(source);
    assert!(Arc::ptr_eq(&wrapped, &witness));
    assert_eq!(Arc::strong_count(&witness), 2);
}

/// Each fixed source converts independently of the target's opaque parameters.
#[test]
fn variant_from_wraps_each_source_for_multiple_type_parameters() {
    let error = "z".parse::<u8>().unwrap_err();
    assert_eq!(
        GenericError::<u8, bool>::from(error.clone()),
        GenericError::Parse(error),
    );
    let invalid = [u8::MAX];
    let utf8 = core::str::from_utf8(&invalid).unwrap_err();
    assert_eq!(
        GenericError::<u8, bool>::from(utf8),
        GenericError::Utf8(utf8),
    );
    let operational = GenericError::Operational(Opaque, Opaque);
    assert!(matches!(operational, GenericError::Operational(_, _)));
    assert!(matches!(
        GenericError::<Opaque, Opaque>::from(utf8),
        GenericError::Utf8(_),
    ));
}

/// Grouped rendering accepts both fixed and generic sources without imposing
/// a display or clone bound on the target's operational error parameter.
#[test]
fn variant_from_renders_fixed_and_generic_sources_for_a_generic_error() {
    let error = "z".parse::<u8>().unwrap_err();
    assert_eq!(
        GenericRendered::<u8>::from(error.clone()),
        GenericRendered::Message(error.to_string()),
    );
    assert_eq!(
        GenericRendered::<u8>::from(core::fmt::Error),
        GenericRendered::Message(core::fmt::Error.to_string()),
    );
    assert_eq!(
        GenericRendered::from(GenericSource(7_u8)),
        GenericRendered::Message("generic source".to_owned()),
    );
    let operational = GenericRendered::Operational(Opaque);
    assert!(matches!(operational, GenericRendered::Operational(_)));
    assert!(matches!(
        GenericRendered::from(GenericSource(Opaque)),
        GenericRendered::Message(message) if message == "generic source",
    ));
}

#[derive(Debug)]
struct Low(u8);

impl core::fmt::Display for Low {
    fn fmt(&self, _: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        Err(core::fmt::Error)
    }
}

impl Error for Low {}

#[derive(Debug)]
enum High {
    Low(Low),
}

impl core::fmt::Display for High {
    fn fmt(&self, _: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        Err(core::fmt::Error)
    }
}

thin_rust_error::variant_from!(High { Low(Low) });

#[derive(Debug)]
enum Owner {
    Shared(Arc<Low>),
}

thin_rust_error::variant_from!(Owner { Shared(Low) via Arc::new });

/// The owned form hands the source itself to the named function.
#[test]
fn an_owned_conversion_keeps_the_source_it_was_given() {
    let Owner::Shared(shared) = Owner::from(Low(3));
    assert_eq!(shared.0, 3);
    assert_eq!(Arc::strong_count(&shared), 1);
}
thin_rust_error::error_sources!(High, Low);

/// A cause produced by a counted expression is evaluated once, and the
/// converted error still gives the original cause with its type.
#[test]
fn a_counted_cause_converts_once_and_stays_the_source() {
    let calls = AtomicUsize::new(0);
    let produce = || -> Result<(), Low> {
        calls.fetch_add(1, Ordering::Relaxed);
        Err(Low(7))
    };
    let convert = || -> Result<(), High> { Ok(produce()?) };
    let error = convert().unwrap_err();
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let source = error.source().expect("the variant holds its cause");
    assert!(matches!(source.downcast_ref::<Low>(), Some(Low(7))));
    let High::Low(original) = &error;
    assert!(core::ptr::addr_eq(source, core::ptr::from_ref(original)));
}
