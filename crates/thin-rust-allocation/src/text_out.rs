// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The append target that a text writer emits into.

use alloc::string::String;
use core::fmt;

/// An infallible append target for text fragments.
///
/// Implemented here by [`String`]. An emitter takes it as a generic bound, so one
/// writer serves a string, a bounded sink and a stream without an indirect call.
/// The trait also works as `&mut dyn TextOut`, the form that
/// [`Memory::append_text`](crate::Memory::append_text) lends.
///
/// It has no read-back, rewind or length. An emitter cannot inspect or retract
/// what it has emitted, so it is safe to point at a sink that has already drained.
///
/// ```
/// use thin_rust_allocation::TextOut;
///
/// fn greet<W: TextOut + ?Sized>(out: &mut W) {
///     out.push_str("hello");
///     out.push('!');
/// }
///
/// let mut text = String::new();
/// greet(&mut text);
/// assert_eq!(text, "hello!");
/// assert!(!TextOut::failed(&text));
/// ```
pub trait TextOut: fmt::Write {
    /// Maximum raw byte extent a writer may examine before it polls.
    /// The default sets no limit.
    fn scan_limit(&self) -> usize {
        usize::MAX
    }

    /// Admit a scan before it examines that byte extent. False stops the writer.
    fn checkpoint(&mut self, _bytes: usize) -> bool {
        !self.failed()
    }
    /// Append `text`.
    fn push_str(&mut self, text: &str);

    /// Append one character.
    fn push(&mut self, ch: char);

    /// Whether the destination has failed and is discarding further fragments.
    ///
    /// Emitters poll this at their innermost loop so a failed sink costs one
    /// fragment of formatting rather than a whole document. Always `false` for
    /// an in-memory target, which cannot fail.
    fn failed(&self) -> bool {
        false
    }
}

impl TextOut for String {
    #[inline]
    fn push_str(&mut self, text: &str) {
        Self::push_str(self, text);
    }

    #[inline]
    fn push(&mut self, ch: char) {
        Self::push(self, ch);
    }
}
