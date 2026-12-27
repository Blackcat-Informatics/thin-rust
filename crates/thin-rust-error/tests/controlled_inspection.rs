// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The acceptance cases of the error contract: a complete visit, a skipped
//! list, an early stop, a visitor failure and an allocation-free visit.

#![forbid(unsafe_code)]

use core::convert::Infallible;
use core::fmt::{self, Write};
use std::error::Error;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_error::{
    ControlledVisitor, ErrorValue, ErrorVisitor, Flow, Inspection, StructuredError, inspect,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// A cause that refuses every attempt to render it.
struct Silent;

impl fmt::Debug for Silent {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Err(fmt::Error)
    }
}

impl fmt::Display for Silent {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Err(fmt::Error)
    }
}

impl Error for Silent {}

impl StructuredError for Silent {
    thin_rust_error::error_visit! { @record self {} => "frame.source" {} }
}

struct Part {
    label: Option<&'static str>,
    delta: i64,
}

impl StructuredError for Part {
    thin_rust_error::error_visit! {
        @record self { label, delta } => "frame.part" {
            "label" => Value(self.label.map_or(ErrorValue::Absent, ErrorValue::Text)),
            "delta" => Signed(i128::from(self.delta)),
        }
    }
}

struct Frame {
    offset: u64,
    prefix: [u8; 2],
    parts: [Part; 2],
    cause: Silent,
}

impl fmt::Debug for Frame {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Err(fmt::Error)
    }
}

impl fmt::Display for Frame {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Err(fmt::Error)
    }
}

impl StructuredError for Frame {
    thin_rust_error::error_visit! {
        @record self { offset, prefix, parts, cause } => "frame.short" {
            "offset" => Unsigned(u128::from(self.offset)),
            "prefix" => Bytes(&self.prefix),
            "parts" => List(self.parts.iter().map(|part| ErrorValue::Record(part))),
            "cause" => Cause(&self.cause),
        }
    }
}

impl Error for Frame {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.cause)
    }
}

fn frame() -> Frame {
    Frame {
        offset: 9,
        prefix: [0x00, 0xff],
        parts: [
            Part {
                label: Some(""),
                delta: -1,
            },
            Part {
                label: None,
                delta: 0,
            },
        ],
        cause: Silent,
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Refused(usize);

/// Writes one line of every event it receives and enters each record and cause.
#[derive(Default)]
struct Trace<'error> {
    text: String,
    prefix: Option<&'error [u8]>,
    cause: Option<&'error dyn StructuredError>,
    records: usize,
    skip_list: Option<&'static str>,
    stop_at: Option<&'static str>,
    fail_at_record: Option<usize>,
}

impl<'error> Trace<'error> {
    fn note(&mut self, event: fmt::Arguments<'_>) {
        // Writing to a string cannot fail.
        let _ = self.text.write_fmt(event);
    }

    fn enter(&mut self, nested: &'error dyn StructuredError) -> Result<Flow, Refused> {
        let end = inspect(nested, self)?;
        self.note(format_args!("}}"));
        Ok(match end {
            Inspection::Complete => Flow::Continue,
            Inspection::Stopped => Flow::Stop,
        })
    }
}

impl<'error> ControlledVisitor<'error> for Trace<'error> {
    type Failure = Refused;

    fn variant(&mut self, code: &'static str) -> Result<Flow, Refused> {
        self.note(format_args!("{code};"));
        Ok(Flow::Continue)
    }

    fn value(
        &mut self,
        name: Option<&'static str>,
        value: ErrorValue<'error>,
    ) -> Result<Flow, Refused> {
        if name.is_some() && name == self.stop_at {
            return Ok(Flow::Stop);
        }
        let name = name.unwrap_or("-");
        match value {
            ErrorValue::Absent => self.note(format_args!("{name}=absent;")),
            ErrorValue::Unsigned(number) => self.note(format_args!("{name}=u{number};")),
            ErrorValue::Signed(number) => self.note(format_args!("{name}=i{number};")),
            ErrorValue::Text(text) => self.note(format_args!("{name}=text{text:?};")),
            ErrorValue::Bytes(bytes) => {
                self.prefix = Some(bytes);
                self.note(format_args!("{name}=bytes{bytes:02x?};"));
            }
            ErrorValue::Record(record) => {
                self.records += 1;
                if Some(self.records) == self.fail_at_record {
                    return Err(Refused(self.records));
                }
                self.note(format_args!("{name}={{"));
                return self.enter(record);
            }
            ErrorValue::Cause(cause) => {
                self.cause = Some(cause);
                self.note(format_args!("{name}=cause{{"));
                return self.enter(cause);
            }
            _ => self.note(format_args!("{name}=other;")),
        }
        Ok(Flow::Continue)
    }

    fn begin_list(&mut self, name: Option<&'static str>, length: usize) -> Result<Flow, Refused> {
        if name.is_some() && name == self.stop_at {
            return Ok(Flow::Stop);
        }
        if name.is_some() && name == self.skip_list {
            return Ok(Flow::Skip);
        }
        self.note(format_args!("{}[{length};", name.unwrap_or("-")));
        Ok(Flow::Continue)
    }

    fn end_list(&mut self) -> Result<Flow, Refused> {
        self.note(format_args!("]"));
        Ok(Flow::Continue)
    }

    fn begin_record(
        &mut self,
        name: Option<&'static str>,
        code: &'static str,
    ) -> Result<Flow, Refused> {
        if Some(code) == self.stop_at {
            return Ok(Flow::Stop);
        }
        if Some(code) == self.skip_list {
            return Ok(Flow::Skip);
        }
        self.note(format_args!("{}=({code};", name.unwrap_or("-")));
        Ok(Flow::Continue)
    }

    fn end_record(&mut self) -> Result<Flow, Refused> {
        self.note(format_args!(")"));
        Ok(Flow::Continue)
    }
}

const COMPLETE: &str = "frame.short;offset=u9;prefix=bytes[00, ff];parts[2;\
    -={frame.part;label=text\"\";delta=i-1;}-={frame.part;label=absent;delta=i0;}]\
    cause=cause{frame.source;}";

#[test]
fn a_complete_visit_recovers_every_value_and_borrows_the_original() {
    let error = frame();
    let mut trace = Trace::default();
    assert_eq!(inspect(&error, &mut trace), Ok(Inspection::Complete));
    assert_eq!(trace.text, COMPLETE);
    assert!(core::ptr::eq(
        trace.prefix.expect("the prefix was visited"),
        &raw const error.prefix
    ));
    assert!(core::ptr::addr_eq(
        trace.cause.expect("the cause was visited"),
        &raw const error.cause
    ));
    // The standard source is the same original cause, with its type intact.
    let source = error.source().expect("the frame has a cause");
    assert!(core::ptr::addr_eq(source, &raw const error.cause));
    assert!(source.is::<Silent>());
}

#[test]
fn a_skipped_list_delivers_its_neighbors_and_none_of_its_entries() {
    let error = frame();
    let mut trace = Trace {
        skip_list: Some("parts"),
        ..Trace::default()
    };
    assert_eq!(inspect(&error, &mut trace), Ok(Inspection::Complete));
    assert_eq!(
        trace.text,
        "frame.short;offset=u9;prefix=bytes[00, ff];cause=cause{frame.source;}"
    );
    assert_eq!(trace.records, 0);
}

#[test]
fn a_stop_ends_the_visit_and_leaves_the_error_complete() {
    let error = frame();
    let mut trace = Trace {
        stop_at: Some("prefix"),
        ..Trace::default()
    };
    assert_eq!(inspect(&error, &mut trace), Ok(Inspection::Stopped));
    assert_eq!(trace.text, "frame.short;offset=u9;");
    assert!(trace.cause.is_none());

    let mut again = Trace::default();
    assert_eq!(inspect(&error, &mut again), Ok(Inspection::Complete));
    assert_eq!(again.text, COMPLETE);
}

#[test]
fn a_visitor_failure_returns_unchanged_before_the_next_record() {
    let error = frame();
    let mut trace = Trace {
        fail_at_record: Some(1),
        ..Trace::default()
    };
    assert_eq!(inspect(&error, &mut trace), Err(Refused(1)));
    assert_eq!(
        trace.text,
        "frame.short;offset=u9;prefix=bytes[00, ff];parts[2;"
    );
    assert_eq!(trace.records, 1);
    assert!(trace.cause.is_none());
}

#[test]
fn an_error_without_fields_or_cause_reports_only_its_code() {
    #[derive(Debug)]
    enum Bare {
        Only,
    }
    impl fmt::Display for Bare {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("bare")
        }
    }
    impl StructuredError for Bare {
        thin_rust_error::error_visit! { Only => "frame.bare" {} }
    }
    impl Error for Bare {}

    let mut trace = Trace::default();
    assert_eq!(inspect(&Bare::Only, &mut trace), Ok(Inspection::Complete));
    assert_eq!(trace.text, "frame.bare;");
    assert!(trace.cause.is_none());
    assert!(Bare::Only.source().is_none());
}

/// Reports nested lists and records through events and never asks whether
/// the consumer has stopped.
struct Eager;

impl StructuredError for Eager {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("eager");
        visitor.begin_record(Some("head"), "eager.head");
        visitor.begin_list(Some("inner"), 1);
        visitor.begin_record(None, "eager.entry");
        visitor.value(Some("depth"), ErrorValue::Unsigned(2));
        visitor.end_record();
        visitor.end_list();
        visitor.value(Some("after_inner"), ErrorValue::Boolean(true));
        visitor.end_record();
        visitor.value(Some("tail"), ErrorValue::Unsigned(7));
    }
}

#[test]
fn a_producer_that_never_checks_for_a_stop_is_still_muted() {
    // A skip covers every nested event through the matching end and no more.
    let mut skipped = Trace {
        skip_list: Some("eager.head"),
        ..Trace::default()
    };
    assert_eq!(inspect(&Eager, &mut skipped), Ok(Inspection::Complete));
    assert_eq!(skipped.text, "eager;tail=u7;");

    let mut inner = Trace {
        skip_list: Some("inner"),
        ..Trace::default()
    };
    assert_eq!(inspect(&Eager, &mut inner), Ok(Inspection::Complete));
    assert_eq!(
        inner.text,
        "eager;head=(eager.head;after_inner=other;)tail=u7;"
    );

    let mut stopped = Trace {
        stop_at: Some("eager.entry"),
        ..Trace::default()
    };
    assert_eq!(inspect(&Eager, &mut stopped), Ok(Inspection::Stopped));
    assert_eq!(stopped.text, "eager;head=(eager.head;inner[1;");
}

/// Counts events and enters each record and cause without allocating.
#[derive(Default)]
struct Count {
    events: usize,
}

impl Count {
    fn one(&mut self) -> Flow {
        self.events += 1;
        Flow::Continue
    }
}

impl<'error> ControlledVisitor<'error> for Count {
    type Failure = Infallible;

    fn variant(&mut self, _: &'static str) -> Result<Flow, Infallible> {
        Ok(self.one())
    }

    fn value(
        &mut self,
        _: Option<&'static str>,
        value: ErrorValue<'error>,
    ) -> Result<Flow, Infallible> {
        if let ErrorValue::Record(nested) | ErrorValue::Cause(nested) = value
            && inspect(nested, self)? == Inspection::Stopped
        {
            return Ok(Flow::Stop);
        }
        Ok(self.one())
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) -> Result<Flow, Infallible> {
        Ok(self.one())
    }

    fn end_list(&mut self) -> Result<Flow, Infallible> {
        Ok(self.one())
    }

    fn begin_record(
        &mut self,
        _: Option<&'static str>,
        _: &'static str,
    ) -> Result<Flow, Infallible> {
        Ok(self.one())
    }

    fn end_record(&mut self) -> Result<Flow, Infallible> {
        Ok(self.one())
    }
}

#[test]
fn a_controlled_visit_allocates_nothing() {
    let error = frame();
    let mut count = Count::default();
    let window = CurrentThreadWindow::open();
    let end = inspect(&error, &mut count);
    let measured = window.close();
    assert_eq!(end, Ok(Inspection::Complete));
    // The frame gives one code, three values and a list pair. The list holds
    // two entries, each a part of one code and two values. The cause gives
    // one code.
    assert_eq!(count.events, 15);
    assert_eq!(measured.allocations, 0);
}

#[derive(Debug)]
enum Wrapped {
    Source(Silent),
    Plain,
}

impl fmt::Display for Wrapped {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Err(fmt::Error)
    }
}

thin_rust_error::error_sources!(Wrapped, Source);

#[test]
fn a_declared_source_is_the_original_cause_with_its_type() {
    let wrapped = Wrapped::Source(Silent);
    let Wrapped::Source(original) = &wrapped else {
        unreachable!("the value was built as a source")
    };
    let source = wrapped.source().expect("the variant carries a cause");
    assert!(core::ptr::addr_eq(source, core::ptr::from_ref(original)));
    assert!(source.is::<Silent>());
    assert!(Wrapped::Plain.source().is_none());
}

/// Counts how often the producer computes its later fields.
struct Costly<'count> {
    computed: &'count core::cell::Cell<usize>,
    entries: [u8; 3],
}

impl Costly<'_> {
    fn compute(&self, value: u8) -> u128 {
        self.computed.set(self.computed.get() + 1);
        u128::from(value)
    }
}

impl StructuredError for Costly<'_> {
    thin_rust_error::error_visit! {
        @record self { computed, entries } => "costly" {
            "first" => Unsigned(self.compute(1)),
            "entries" => List(self.entries.iter().map(|entry| ErrorValue::Unsigned(self.compute(*entry)))),
            "last" => Unsigned(self.compute(9)),
        }
    }
}

#[test]
fn a_macro_producer_computes_nothing_after_a_stop() {
    let computed = core::cell::Cell::new(0);
    let error = Costly {
        computed: &computed,
        entries: [2, 3, 4],
    };
    let mut at_first = Trace {
        stop_at: Some("first"),
        ..Trace::default()
    };
    assert_eq!(inspect(&error, &mut at_first), Ok(Inspection::Stopped));
    assert_eq!(computed.get(), 1);

    computed.set(0);
    let mut skipped = Trace {
        skip_list: Some("entries"),
        ..Trace::default()
    };
    assert_eq!(inspect(&error, &mut skipped), Ok(Inspection::Complete));
    assert_eq!(computed.get(), 2);
    assert_eq!(skipped.text, "costly;first=u1;last=u9;");

    // A stop at the list computes no entry and not the field after it.
    computed.set(0);
    let mut at_list = Trace {
        stop_at: Some("entries"),
        ..Trace::default()
    };
    assert_eq!(inspect(&error, &mut at_list), Ok(Inspection::Stopped));
    assert_eq!(at_list.text, "costly;first=u1;");
    assert_eq!(computed.get(), 1);
}

#[test]
fn skipping_a_nested_record_omits_its_producer_and_keeps_the_next_field() {
    struct Nested;
    impl StructuredError for Nested {
        fn visit<'a>(&'a self, visitor: &mut dyn ErrorVisitor<'a>) {
            visitor.variant("nested");
            thin_rust_error::visit_record(visitor, Some("outer"), "outer", |v| {
                thin_rust_error::visit_record(v, Some("inner"), "inner", |_| unreachable!());
                v.value(Some("last"), ErrorValue::Unsigned(3));
            });
        }
    }
    let mut trace = Trace {
        skip_list: Some("inner"),
        ..Trace::default()
    };
    assert_eq!(inspect(&Nested, &mut trace), Ok(Inspection::Complete));
    assert_eq!(trace.text, "nested;outer=(outer;last=u3;)");
}
