// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Borrowed error inspection, independent of human presentation.
//!
//! Producers report a stable variant code and every semantic field. A consumer
//! handles this fixed value algebra, rather than matching each producer's enum.
//! Stable nested owners are references a consumer can put on its own work list.
//! Temporary views emit balanced record events with fields borrowed from their
//! original owner. Inspection neither formats nor clones a payload.
//!
//! [`ErrorVisitor`] receives every field. [`ControlledVisitor`] and
//! [`inspect`] add skipping, early stop and a visitor failure for a consumer
//! that needs them. A producer needs no change for either.
//!
//! # Cost
//!
//! Nothing runs until an error is visited. An error type gains no field and
//! no size from this crate: [`StructuredError`] is implemented on the
//! caller's own type, so `Result<T, E>` is as wide as the caller's `E` makes
//! it. A visit allocates nothing. It makes one dynamic call for each event,
//! through `&mut dyn ErrorVisitor`, and a producer written with
//! [`error_visit!`](crate::error_visit) or [`visit_list`] makes one more,
//! [`ErrorVisitor::is_stopped`], before each field and list entry and once
//! at the end of a list. A list also queries [`ErrorVisitor::is_skipping`] once.
//! A record of three fields is four events and three
//! such queries. That indirection
//! lets a nested cause be held as `&dyn StructuredError` and keeps one
//! compiled `visit` for each error type, however many visitors read it.
//! [`ErrorValue`] is at most 32 bytes and is passed by value.
//!
//! # The `std` feature
//!
//! The crate links `core` only. The default feature `std` adds the
//! implementations for `String`, `TryReserveError`, `SystemTimeError`,
//! `std::io::ErrorKind` and `std::io::Error`, and the items `IoFailure`,
//! `io_error` and `io_error_kind_name`. Only this crate can implement its
//! trait for those types, which is why the feature exists. It changes no
//! other item. The crate has this one feature on purpose: a build with
//! `alloc` and no `std` does not get the implementations for `String` and
//! `TryReserveError`, and reports such a value through its own field.

#![forbid(unsafe_code)]
#![no_std]

#[cfg(feature = "std")]
extern crate std;

mod control;
mod convert;
mod debug;
#[cfg(feature = "std")]
mod host;
#[cfg(feature = "std")]
mod io;
mod macros;
mod render;
pub use render::{Diagnostic, render_into};
mod standard;
mod visit;
pub use control::{ControlledVisitor, Flow, Inspection, inspect};
pub use visit::{VisitError, VisitMessages};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
#[cfg(feature = "std")]
pub use io::{IoFailure, io_error, io_error_kind_name};

/// An error, or a structured compound value carried by an error.
///
/// Variant codes and field names are stable public identities. Adding a producer
/// variant or field does not add a variant to [`ErrorValue`]. Implementations
/// report all semantic fields, including explicit absence and empty lists.
/// Standard-library I/O categories report a portable `name` for public stable
/// categories and the original `native_discriminant` for every category.
/// That native discriminant is compiler-specific, not a persistent error code;
/// hidden or future categories have an absent name and retain their exact value.
///
/// Write the implementation with [`error_visit!`](crate::error_visit), which
/// refuses to compile when a variant or field is left out.
pub trait StructuredError {
    /// Report this value's variant and fields without rendering it to text.
    /// Borrowed payloads remain valid for the original value's lifetime.
    ///
    /// An implementation calls `variant` once, then one event for each field
    /// in a fixed order, and closes every list and record it opens. It may
    /// return early once [`ErrorVisitor::is_stopped`] is true. It allocates
    /// nothing and does not panic. The implementation for
    /// [`Infallible`](core::convert::Infallible) is the exception: no such
    /// value exists, and it panics if it is ever reached.
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>);
}

/// An original error whose typed fields survive shared or boxed type erasure.
/// Standard error upcasting preserves downcasting and the source chain, while
/// structured upcasting preserves borrowed fields without rendering a message.
///
/// Every type that is an `Error`, a [`StructuredError`], `Send` and `Sync`
/// has this trait; it is never implemented by hand. Holding one as
/// `Box<dyn NativeError>` is the caller's allocation.
pub trait NativeError: core::error::Error + StructuredError + Send + Sync {}
impl<T: core::error::Error + StructuredError + Send + Sync> NativeError for T {}

/// One field value. These primitive kinds form a closed interchange algebra.
///
/// Compound values use [`Self::Record`] or [`Self::Cause`]; lists
/// use the visitor's list events. New producer variants and fields therefore do
/// not require a consumer wildcard or an enum mirror. Float bit patterns retain
/// every value, including negative zero and NaN payloads, without formatting.
///
/// The enum is exhaustive on purpose. A consumer that must handle every
/// kind, such as a serializer, matches without a wildcard, and the compiler
/// then proves that no field can be dropped unseen. A further kind is
/// therefore a breaking release of this crate.
///
/// A value is `Copy`, borrows its payload from the error for `'error` and
/// owns nothing. Its `Debug` form names the type only, so that printing one
/// never renders a payload or walks a cause.
#[derive(Clone, Copy)]
pub enum ErrorValue<'error> {
    /// An optional field is present in the schema but has no value.
    Absent,
    /// An exact unsigned integer, including full-width capacity counters.
    Unsigned(u128),
    /// An exact signed integer.
    Signed(i128),
    /// A Boolean condition.
    Boolean(bool),
    /// An IEEE 754 `binary32` value's original bits.
    Float32Bits(u32),
    /// An IEEE 754 `binary64` value's original bits.
    Float64Bits(u64),
    /// One Unicode scalar value.
    Character(char),
    /// A machine-readable code or discriminant, distinct from prose.
    Code(&'error str),
    /// Text that is itself data, such as an input lexical form.
    Text(&'error str),
    /// A genuine caller or external message, not a rendered native cause.
    Message(&'error str),
    /// An opaque identifier such as an IRI, a path or a key. Inspection does
    /// not parse or normalize its bytes.
    Identifier(&'error str),
    /// Original bytes, without an encoding or allocation.
    Bytes(&'error [u8]),
    /// A byte quantity, distinct from an unqualified integer.
    ByteCount(u128),
    /// A nested error retaining its own stable variant and fields.
    Cause(&'error dyn StructuredError),
    /// A compound non-error payload retaining its variant and fields.
    Record(&'error dyn StructuredError),
}

// A debug view must not accidentally render a retained or recursively nested
// cause. The visitor, not Debug, is the complete structural interface.
crate::debug_non_exhaustive!(['error] ErrorValue<'error> {});

/// Receives one structured error and its fields.
///
/// A value starts with `variant`. Named fields have `Some(name)`; list entries
/// have `None`. A list's begin/end pair encloses its values, including nested
/// lists. Nested records/causes are borrowed values: the producer does not call
/// their visitor recursively. No method has a default that can discard a field.
pub trait ErrorVisitor<'error> {
    /// Stable identity of the current error or compound payload variant.
    fn variant(&mut self, code: &'static str);

    /// A named field or an unnamed list entry, preserving its primitive kind.
    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>);

    /// Begin a named list field or an unnamed nested list entry. `length` is
    /// the number of entries the list holds, whether or not the visit reads
    /// them all.
    fn begin_list(&mut self, name: Option<&'static str>, length: usize);

    /// End the most recently begun list.
    fn end_list(&mut self);

    /// Begin a compound view whose temporary adapter need not survive inspection.
    /// Its field values still borrow the original owner for `'error`. A named
    /// record is a field; an unnamed record is an entry of the enclosing list.
    fn begin_record(&mut self, name: Option<&'static str>, code: &'static str);

    /// End the most recently begun record, after its fields and nested lists.
    fn end_record(&mut self);

    /// Whether the current list or record is being skipped. A producer
    /// may omit its contents but must still send the matching end event
    /// unless the visit stops. The default requests all contents.
    fn is_skipping(&self) -> bool {
        false
    }

    /// Whether the consumer has stopped the visit. A producer may return as
    /// soon as this is true and may also ignore it: [`inspect`] delivers no
    /// event after a stop either way. A visitor without control never stops.
    ///
    /// A visitor that returns true must accept that the producer returns at
    /// once, without the end of a list or record it has begun.
    fn is_stopped(&self) -> bool {
        false
    }
}

/// Visit a record, omitting the call to `fields` when its begin event
/// requests a skip or stop. A skip balances the record and permits siblings.
/// The helper allocates nothing and propagates panics from the callbacks.
pub fn visit_record<'error>(
    visitor: &mut dyn ErrorVisitor<'error>,
    name: Option<&'static str>,
    code: &'static str,
    fields: impl FnOnce(&mut dyn ErrorVisitor<'error>),
) {
    if visitor.is_stopped() {
        return;
    }
    visitor.begin_record(name, code);
    if !visitor.is_stopped() && !visitor.is_skipping() {
        fields(visitor);
    }
    if !visitor.is_stopped() {
        visitor.end_record();
    }
}

/// Emit a borrowed list without materializing or cloning its items.
///
/// The iterator's exact length includes absent entries. A consumer receives an
/// empty begin/end pair for an empty list, rather than losing the field.
///
/// The visitor is asked whether it has stopped before each entry is taken
/// from the iterator. After a stop no further entry is computed and the list
/// is left open, as [`ErrorVisitor::is_stopped`] allows. The function
/// draws no entries when the list is skipped. It allocates nothing of
/// its own and propagates panics from the iterator and visitor.
pub fn visit_list<'error>(
    visitor: &mut dyn ErrorVisitor<'error>,
    name: Option<&'static str>,
    values: impl ExactSizeIterator<Item = ErrorValue<'error>>,
) {
    visitor.begin_list(name, values.len());
    if visitor.is_stopped() {
        return;
    }
    if !visitor.is_skipping() {
        for value in values {
            visitor.value(None, value);
            if visitor.is_stopped() {
                return;
            }
        }
    }
    visitor.end_list();
}
