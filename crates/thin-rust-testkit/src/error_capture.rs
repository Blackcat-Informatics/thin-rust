// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A generic test consumer of borrowed error events, without native enum mirrors.

use std::borrow::Cow;

use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

/// A caller-owned refusal whose native fields must survive without rendering.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CallerRefusal {
    /// Original full-width admission boundary, independent of host pointer width.
    pub limit: u128,
}

impl core::fmt::Display for CallerRefusal {
    fn fmt(&self, _: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        panic!("the original caller refusal must not be formatted");
    }
}

impl core::fmt::Debug for CallerRefusal {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(self, formatter)
    }
}

impl std::error::Error for CallerRefusal {}

impl StructuredError for CallerRefusal {
    thin_rust_error::error_visit! {
        @record self { limit } => "caller-refused" { "limit" => Unsigned(self.limit) }
    }
}

/// One original event, with list boundaries and unnamed entries preserved.
#[derive(Clone, Copy, Debug)]
pub enum Event<'error> {
    /// A named field or unnamed list entry.
    Value(Option<&'static str>, ErrorValue<'error>),
    /// A list's original name and exact element count.
    BeginList(Option<&'static str>, usize),
    /// End of the most recent list.
    EndList,
    /// A compound view's stable identity and original field name.
    BeginRecord(Option<&'static str>, &'static str),
    /// End of the most recent compound view.
    EndRecord,
}

/// One producer's complete event stream. Nested payloads remain borrowed.
#[derive(Debug)]
#[must_use]
pub struct Capture<'error> {
    /// The producer's stable variant identity.
    pub code: &'static str,
    /// Every field and list event in original order.
    pub events: Vec<Event<'error>>,
}

impl<'error> Capture<'error> {
    /// Inspect one value; no native Debug/Display or cloning is needed.
    ///
    /// # Panics
    /// Fails a producer that omits or repeats its variant identity.
    pub fn read(error: &'error dyn StructuredError) -> Self {
        Self::read_with_buffer(error, Vec::new())
    }

    /// Inspect using a reusable event buffer, preserving its existing capacity.
    /// This lets allocation controls exclude the consumer's own destination.
    ///
    /// # Panics
    /// Fails a producer that omits or repeats its variant identity.
    pub fn read_with_buffer(
        error: &'error dyn StructuredError,
        mut events: Vec<Event<'error>>,
    ) -> Self {
        events.clear();
        let mut sink = Sink { code: None, events };
        error.visit(&mut sink);
        Self {
            code: sink.code.expect("the producer must report its variant"),
            events: sink.events,
        }
    }

    /// Borrow the captured events for traversal without copying inline records.
    pub fn view(&self) -> CaptureView<'_, 'error> {
        CaptureView {
            code: self.code,
            events: Cow::Borrowed(&self.events),
        }
    }

    /// Read compound entries of a named list through the same generic consumer.
    ///
    /// # Panics
    /// Fails for a missing list, a noncompound entry or unbalanced events.
    #[must_use]
    pub fn records(&self, name: &str) -> Vec<Self> {
        self.view()
            .records(name)
            .map(CaptureView::into_capture)
            .collect()
    }

    /// Read an expected named scalar or compound field.
    ///
    /// # Panics
    /// Fails if the producer did not report the expected value field.
    #[must_use]
    pub fn field(&self, name: &str) -> ErrorValue<'error> {
        self.view().field(name)
    }

    /// Inspect one borrowed compound field, without recursively visiting others.
    ///
    /// # Panics
    /// Fails for a missing or noncompound field.
    pub fn child(&self, name: &str) -> Self {
        self.view().child(name).into_capture()
    }
}

/// A record in a capture. Inline entries borrow their events. A producer
/// reached through a cause or record reference supplies a fresh event stream.
#[derive(Debug)]
#[must_use]
pub struct CaptureView<'capture, 'error> {
    /// Stable identity of this record.
    pub code: &'static str,
    /// Fields in visit order, excluding the outer record delimiters.
    pub events: Cow<'capture, [Event<'error>]>,
}

impl<'error> CaptureView<'_, 'error> {
    fn into_capture(self) -> Capture<'error> {
        Capture {
            code: self.code,
            events: self.events.into_owned(),
        }
    }

    fn read(value: &'error dyn StructuredError) -> Self {
        let capture = Capture::read(value);
        Self {
            code: capture.code,
            events: Cow::Owned(capture.events),
        }
    }

    fn frame_end(&self, start: usize) -> usize {
        let mut depth = 1;
        for (end, event) in self.events.iter().enumerate().skip(start + 1) {
            match event {
                Event::BeginList(..) | Event::BeginRecord(..) => depth += 1,
                Event::EndList | Event::EndRecord => depth -= 1,
                Event::Value(..) => {}
            }
            if depth == 0 {
                return end;
            }
        }
        panic!("the compound field has no terminator");
    }

    /// Iterate the records in a named list. Only visited entries require work
    /// after the list boundary is located.
    ///
    /// # Panics
    /// Fails for a missing list, an unbalanced frame or a noncompound entry.
    pub fn records(&self, name: &str) -> impl Iterator<Item = CaptureView<'_, 'error>> {
        let (start, _) = self
            .root_events()
            .find(|(_, event)| matches!(event, Event::BeginList(Some(field), _) if *field == name))
            .expect("the expected list is missing");
        let end = self.frame_end(start);
        let mut index = start + 1;
        std::iter::from_fn(move || {
            if index >= end {
                return None;
            }
            let entry = match self.events[index] {
                Event::BeginRecord(None, code) => {
                    let body = index + 1;
                    index = self.frame_end(index) + 1;
                    CaptureView {
                        code,
                        events: Cow::Borrowed(&self.events[body..index - 1]),
                    }
                }
                Event::Value(None, ErrorValue::Record(value) | ErrorValue::Cause(value)) => {
                    index += 1;
                    CaptureView::read(value)
                }
                _ => panic!("the expected record list has a noncompound entry"),
            };
            Some(entry)
        })
    }

    fn root_events(&self) -> impl Iterator<Item = (usize, &Event<'error>)> {
        let mut depth = 0_usize;
        self.events
            .iter()
            .enumerate()
            .filter_map(move |(index, event)| {
                let root = depth == 0;
                match event {
                    Event::BeginList(..) | Event::BeginRecord(..) => depth += 1,
                    Event::EndList | Event::EndRecord => {
                        depth = depth.checked_sub(1).expect("balanced compound events");
                    }
                    Event::Value(..) => {}
                }
                root.then_some((index, event))
            })
    }
    /// Read an expected named scalar or compound field.
    ///
    /// # Panics
    /// Fails if the producer did not report the expected value field.
    #[must_use]
    pub fn field(&self, name: &str) -> ErrorValue<'error> {
        self.root_events()
            .find_map(|(_, event)| match event {
                Event::Value(Some(field), value) if *field == name => Some(*value),
                _ => None,
            })
            .expect("the expected structured field is missing")
    }

    /// Inspect one borrowed compound field, without recursively visiting others.
    ///
    /// # Panics
    /// Fails for a missing or noncompound field.
    pub fn child(&self, name: &str) -> CaptureView<'_, 'error> {
        for (index, event) in self.root_events() {
            match event {
                Event::Value(Some(field), ErrorValue::Cause(value) | ErrorValue::Record(value))
                    if *field == name =>
                {
                    return CaptureView::read(*value);
                }
                Event::BeginRecord(Some(field), code) if *field == name => {
                    return CaptureView {
                        code,
                        events: Cow::Borrowed(&self.events[index + 1..self.frame_end(index)]),
                    };
                }
                _ => {}
            }
        }
        panic!("the expected structured field is not compound");
    }
}

#[derive(Default)]
struct Sink<'error> {
    code: Option<&'static str>,
    events: Vec<Event<'error>>,
}

impl<'error> ErrorVisitor<'error> for Sink<'error> {
    fn variant(&mut self, code: &'static str) {
        assert!(
            self.code.replace(code).is_none(),
            "a producer reported its variant twice"
        );
    }

    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>) {
        self.events.push(Event::Value(name, value));
    }

    fn begin_list(&mut self, name: Option<&'static str>, length: usize) {
        self.events.push(Event::BeginList(name, length));
    }

    fn end_list(&mut self) {
        self.events.push(Event::EndList);
    }

    fn begin_record(&mut self, name: Option<&'static str>, code: &'static str) {
        self.events.push(Event::BeginRecord(name, code));
    }

    fn end_record(&mut self) {
        self.events.push(Event::EndRecord);
    }
}
