// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of an account and of a named address space.

use core::fmt;

/// A refusal of an account, of the allocator or of a named address space.
///
/// The standard source of [`StorageError::Capacity`] is its [`CapacityError`]. Its text
/// is the text of that cause, so a report that prints the whole chain states it twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StorageError {
    /// A logical address space refused the requested count before mutation.
    Capacity(CapacityError),
    /// A concrete allocation layout or live-byte sum cannot be represented.
    SizeOverflow,
    /// A fallible allocation refused its already admitted destination.
    AllocationFailed,
    /// The caller's admission callback refused; it retains its original typed error.
    AdmissionFailed,
    /// A native Display implementation failed without a physical storage refusal.
    FormattingFailed,
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capacity(error) => error.fmt(f),
            Self::SizeOverflow => f.write_str("native allocation layout overflow"),
            Self::AllocationFailed => f.write_str("native destination allocation failed"),
            Self::AdmissionFailed => f.write_str("native workspace admission refused"),
            Self::FormattingFailed => f.write_str("native diagnostic formatting failed"),
        }
    }
}

thin_rust_error::error_sources!(StorageError, Capacity);

impl thin_rust_error::StructuredError for StorageError {
    thin_rust_error::error_visit! {
        Capacity(error) => "storage-capacity" { "cause" => Cause(error) },
        SizeOverflow => "storage-size-overflow" {},
        AllocationFailed => "storage-allocation-failed" {},
        AdmissionFailed => "storage-admission-failed" {},
        FormattingFailed => "storage-formatting-failed" {},
    }
}

/// Exhaustion of one named logical space, distinct from physical allocation.
/// Counts use u128 so even an attempted count beyond a u64 space is reported
/// exactly, without wrapping or replacing the first failure with a layout error.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CapacityError {
    /// The table or address space whose limit was reached.
    pub space: &'static str,
    // Inline bytes preserve the full counts without imposing u128 alignment on
    // every enclosing operational error. No allocation is needed on refusal.
    attempted: [u8; 16],
    limit: [u8; 16],
}

impl CapacityError {
    /// Retain the exact requested count and limit of one logical address space.
    #[must_use]
    pub const fn new(space: &'static str, attempted: u128, limit: u128) -> Self {
        Self {
            space,
            attempted: attempted.to_le_bytes(),
            limit: limit.to_le_bytes(),
        }
    }

    /// The requested total count, including the attempted addition.
    #[must_use]
    pub const fn attempted(self) -> u128 {
        u128::from_le_bytes(self.attempted)
    }

    /// The largest representable count in that space.
    #[must_use]
    pub const fn limit(self) -> u128 {
        u128::from_le_bytes(self.limit)
    }

    /// Check the original producer's next count before it mutates storage.
    ///
    /// # Errors
    /// Returns the named space, exact attempted count and actual address limit.
    pub fn check(space: &'static str, attempted: u128, limit: u128) -> Result<(), Self> {
        if attempted > limit {
            Err(Self::new(space, attempted, limit))
        } else {
            Ok(())
        }
    }

    /// Mint one logical slot after checking its exclusive table count.
    /// The requested count is computed in u128, even at a u64 boundary.
    ///
    /// # Errors
    /// Returns the exact next count and the producer's actual representation limit.
    pub fn slot(space: &'static str, index: u64, limit: u64) -> Result<u64, Self> {
        Self::check(space, u128::from(index) + 1, u128::from(limit))?;
        Ok(index)
    }
}

impl fmt::Debug for CapacityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CapacityError")
            .field("space", &self.space)
            .field("attempted", &self.attempted())
            .field("limit", &self.limit())
            .finish()
    }
}

impl core::hash::Hash for CapacityError {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.space.hash(state);
        self.attempted().hash(state);
        self.limit().hash(state);
    }
}

impl fmt::Display for CapacityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} capacity exhausted: attempted {}, limit {}",
            self.space,
            self.attempted(),
            self.limit()
        )
    }
}

impl core::error::Error for CapacityError {}

impl thin_rust_error::StructuredError for CapacityError {
    thin_rust_error::error_visit! {
        @record self { space, attempted, limit } => "capacity-exceeded" {
            "space" => Code(self.space),
            "attempted" => Unsigned(self.attempted()),
            "limit" => Unsigned(self.limit()),
        }
    }
}

thin_rust_error::variant_from!(StorageError { Capacity(CapacityError) });
