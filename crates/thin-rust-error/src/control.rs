// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Inspection that a consumer can skip, stop or fail.

use crate::{ErrorValue, ErrorVisitor, StructuredError};

/// What a [`ControlledVisitor`] asks for after one event. These three
/// answers are the whole set, so the enum is exhaustive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Deliver the next event.
    Continue,
    /// After `begin_list` or `begin_record`, deliver nothing up to and including
    /// the matching end. After any other event this means [`Flow::Continue`].
    Skip,
    /// Deliver no further event.
    Stop,
}

/// How a visit driven by [`inspect`] ended. A visit that did not fail ends
/// in one of these two ways, so the enum is exhaustive.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inspection {
    /// The producer reported every event that the visitor did not skip.
    Complete,
    /// The visitor returned [`Flow::Stop`].
    Stopped,
}

/// Receives the events of [`ErrorVisitor`] and decides after each one whether
/// the visit continues.
///
/// A producer keeps each list and record balanced: every begin has its own
/// end, in order. Returning `Err` stops the visit. [`inspect`] hands that
/// failure back unchanged. A borrowed [`ErrorValue::Cause`] or [`ErrorValue::Record`] is
/// skipped by not visiting it.
pub trait ControlledVisitor<'error> {
    /// The failure this visitor can report.
    type Failure;

    /// Stable identity of the current error or compound payload variant.
    ///
    /// # Errors
    /// Returns the visitor's own failure, which ends the visit.
    fn variant(&mut self, code: &'static str) -> Result<Flow, Self::Failure>;

    /// A named field or an unnamed list entry.
    ///
    /// # Errors
    /// Returns the visitor's own failure, which ends the visit.
    fn value(
        &mut self,
        name: Option<&'static str>,
        value: ErrorValue<'error>,
    ) -> Result<Flow, Self::Failure>;

    /// Begin a named list field or an unnamed nested list entry.
    ///
    /// # Errors
    /// Returns the visitor's own failure, which ends the visit.
    fn begin_list(
        &mut self,
        name: Option<&'static str>,
        length: usize,
    ) -> Result<Flow, Self::Failure>;

    /// End the most recently begun list that was not skipped.
    ///
    /// # Errors
    /// Returns the visitor's own failure, which ends the visit.
    fn end_list(&mut self) -> Result<Flow, Self::Failure>;

    /// Begin a compound view, as a named field or an unnamed list entry.
    ///
    /// # Errors
    /// Returns the visitor's own failure, which ends the visit.
    fn begin_record(
        &mut self,
        name: Option<&'static str>,
        code: &'static str,
    ) -> Result<Flow, Self::Failure>;

    /// End the most recently begun record that was not skipped.
    ///
    /// # Errors
    /// Returns the visitor's own failure, which ends the visit.
    fn end_record(&mut self) -> Result<Flow, Self::Failure>;
}

/// Visit `error` with a visitor that may skip a nested value, stop or fail.
///
/// No event reaches the visitor after it stops or fails, whether or not the
/// producer checks [`ErrorVisitor::is_stopped`]. The error stays usable, and a
/// new visit sees it complete. Inspection allocates nothing of its own.
///
/// # Errors
/// Returns the first failure the visitor reported, unchanged.
pub fn inspect<'error, V: ControlledVisitor<'error>>(
    error: &'error (impl StructuredError + ?Sized),
    visitor: &mut V,
) -> Result<Inspection, V::Failure> {
    let mut adapter = Adapter {
        visitor,
        skipped: 0,
        stopped: false,
        failure: None,
    };
    error.visit(&mut adapter);
    match adapter.failure {
        Some(failure) => Err(failure),
        None if adapter.stopped => Ok(Inspection::Stopped),
        None => Ok(Inspection::Complete),
    }
}

struct Adapter<'visitor, 'error, V: ControlledVisitor<'error>> {
    visitor: &'visitor mut V,
    /// Depth of nested lists and records inside a skipped one, counting it.
    skipped: usize,
    stopped: bool,
    failure: Option<V::Failure>,
}

impl<'error, V: ControlledVisitor<'error>> Adapter<'_, 'error, V> {
    /// Deliver one event unless the visit is muted, and record its answer.
    fn deliver(
        &mut self,
        opens: bool,
        closes: bool,
        event: impl FnOnce(&mut V) -> Result<Flow, V::Failure>,
    ) {
        if self.stopped {
            return;
        }
        if self.skipped > 0 {
            if opens {
                self.skipped += 1;
            } else if closes {
                self.skipped -= 1;
            }
            return;
        }
        match event(self.visitor) {
            Ok(Flow::Continue) => {}
            Ok(Flow::Skip) => {
                if opens {
                    self.skipped = 1;
                }
            }
            Ok(Flow::Stop) => self.stopped = true,
            Err(failure) => {
                self.stopped = true;
                self.failure = Some(failure);
            }
        }
    }
}

impl<'error, V: ControlledVisitor<'error>> ErrorVisitor<'error> for Adapter<'_, 'error, V> {
    fn variant(&mut self, code: &'static str) {
        self.deliver(false, false, |visitor| visitor.variant(code));
    }

    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>) {
        self.deliver(false, false, |visitor| visitor.value(name, value));
    }

    fn begin_list(&mut self, name: Option<&'static str>, length: usize) {
        self.deliver(true, false, |visitor| visitor.begin_list(name, length));
    }

    fn end_list(&mut self) {
        self.deliver(false, true, ControlledVisitor::end_list);
    }

    fn begin_record(&mut self, name: Option<&'static str>, code: &'static str) {
        self.deliver(true, false, |visitor| visitor.begin_record(name, code));
    }

    fn end_record(&mut self) {
        self.deliver(false, true, ControlledVisitor::end_record);
    }

    fn is_skipping(&self) -> bool {
        self.skipped != 0
    }

    fn is_stopped(&self) -> bool {
        self.stopped
    }
}
