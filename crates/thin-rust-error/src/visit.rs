// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The error of a reader that lends its input to a fallible visitor.

use core::{error::Error, fmt};

/// The two messages of a [`VisitError`], stated by the error of the reader.
pub trait VisitMessages {
    /// Shown for [`VisitError::Input`], such as `the input was refused`.
    const INPUT: &'static str;
    /// Shown for [`VisitError::Visitor`], such as `the visitor refused an event`.
    const VISITOR: &'static str;
}

/// A refused input, or the error of the visitor unchanged.
///
/// A reader names its own error `I` in an alias and implements
/// [`VisitMessages`] for it. The conversion from `I` lets `?` report a refusal.
/// The message names the side that failed, and the source is the inner error.
///
/// ```
/// use thin_rust_error::{VisitError, VisitMessages};
///
/// #[derive(Debug, PartialEq)]
/// struct TooLong;
/// impl VisitMessages for TooLong {
///     const INPUT: &'static str = "the list was refused";
///     const VISITOR: &'static str = "the visitor refused an item";
/// }
///
/// fn visit<E>(
///     items: &[u8],
///     mut visitor: impl FnMut(u8) -> Result<(), E>,
/// ) -> Result<(), VisitError<TooLong, E>> {
///     if items.len() > 3 {
///         Err(TooLong)?;
///     }
///     items.iter().try_for_each(|item| visitor(*item).map_err(VisitError::Visitor))
/// }
///
/// assert_eq!(visit(&[1, 2], Err), Err(VisitError::Visitor(1)));
/// let refused = visit(&[0; 4], Err).unwrap_err();
/// assert_eq!(refused, VisitError::Input(TooLong));
/// assert_eq!(refused.to_string(), "the list was refused");
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisitError<I, E> {
    /// The reader refused the input or a stop was requested.
    Input(I),
    /// The visitor returned an error.
    Visitor(E),
}

impl<I, E> From<I> for VisitError<I, E> {
    fn from(error: I) -> Self {
        Self::Input(error)
    }
}

impl<I: VisitMessages, E> fmt::Display for VisitError<I, E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Input(_) => I::INPUT,
            Self::Visitor(_) => I::VISITOR,
        })
    }
}

impl<I: Error + VisitMessages + 'static, E: Error + 'static> Error for VisitError<I, E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(match self {
            Self::Input(error) => error,
            Self::Visitor(error) => error,
        })
    }
}
