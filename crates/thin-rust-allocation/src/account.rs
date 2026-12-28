// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The accounts that admit live bytes.

use alloc::vec::Vec;
use core::fmt;

use crate::{Memory, StorageError};

/// A borrowed caller's live-capacity admission for one native computation.
pub trait Admission {
    /// Whether this original account carries native progress controls.
    fn progress_enabled(&self) -> bool {
        false
    }
    /// Admit one native work step, or poll with zero, when the original caller
    /// installed progress controls. Resident storage has no external authority.
    /// Operational adapters retain their original typed cause before returning
    /// the inline refusal marker; their public boundary must restore that cause.
    ///
    /// # Errors
    /// Returns an inline refusal before the native step proceeds.
    fn checkpoint(&mut self, _units: u64) -> Result<(), StorageError> {
        Ok(())
    }
    /// Admit the next exact total before allocation; shrink only after destruction.
    ///
    /// # Errors
    /// Returns a refusal, after which the previous total stays admitted.
    fn resize(&mut self, live_bytes: usize) -> Result<(), StorageError>;
}

/// Own one original admission account through its native payload's lifetime.
///
/// Declare this field after every payload and progress carrier that uses its
/// account. Rust destroys fields in declaration order, so its final zero-byte
/// resize then runs only after those owners have died. The original account is
/// moved in once and cannot be detached, copied or replaced through this guard.
///
/// A caller may refuse a shrink. As with native failure cleanup, the guard
/// attempts the refund without replacing an earlier operational failure; a
/// refusing account keeps its outstanding grant according to its own policy.
/// No work or stop callback is polled during destruction.
///
/// ```
/// use thin_rust_allocation::{Memory, OwnedAdmission, Resident};
/// let mut owner = OwnedAdmission::new(Resident);
/// let mut memory = Memory::new(&mut owner);
/// let text = memory.string("original owner")?;
/// memory.release_string(text)?;
/// # Ok::<(), thin_rust_allocation::StorageError>(())
/// ```
pub struct OwnedAdmission<S: Admission> {
    original: S,
}

impl<S: Admission> OwnedAdmission<S> {
    /// Move in a fresh original account whose live total is zero.
    ///
    /// Start its first native computation with [`Memory::new`]. An account
    /// already covering a live payload must remain with that payload; it cannot
    /// be adopted here as a second owner. Later native calls resume the same
    /// guard and its actual live total through [`Memory::resume`].
    pub fn new(original: S) -> Self {
        Self { original }
    }
}

impl<S: Admission> fmt::Debug for OwnedAdmission<S> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OwnedAdmission")
            .finish_non_exhaustive()
    }
}

impl<S: Admission> Admission for OwnedAdmission<S> {
    fn progress_enabled(&self) -> bool {
        self.original.progress_enabled()
    }
    fn checkpoint(&mut self, units: u64) -> Result<(), StorageError> {
        self.original.checkpoint(units)
    }
    fn resize(&mut self, live_bytes: usize) -> Result<(), StorageError> {
        self.original.resize(live_bytes)
    }
}

impl<S: Admission> Drop for OwnedAdmission<S> {
    fn drop(&mut self) {
        // Every native payload and header must already have been destroyed.
        // A refusing refund retains its native grant; Drop cannot replace the
        // computation's original error or claim that refusal was a success.
        let _ = self.original.resize(0);
    }
}

/// A zero-size resident callback with no application capacity preset.
///
/// Accepts each exact native live layout; Memory still checks the layout and
/// performs the actual allocation fallibly. This supplies no borrowed external
/// grant, so resident callers own the returned payload themselves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Resident;

impl Resident {
    /// Appends `value` to `values`, admitting the growth against the vector's
    /// current allocation.
    ///
    /// # Errors
    /// Returns checked layout overflow or allocator refusal.
    pub fn push<T>(values: &mut Vec<T>, value: T) -> Result<(), StorageError> {
        let allocated = values.capacity() * size_of::<T>();
        Memory::resume(&mut Self, allocated).push(values, value)
    }
}

impl Admission for Resident {
    fn resize(&mut self, _live_bytes: usize) -> Result<(), StorageError> {
        Ok(())
    }
}

/// A fixed ceiling on the absolute live-byte total of one native account.
///
/// Each resize compares the requested total with the ceiling independently;
/// admitted bytes are not subtracted from the ceiling. Native progress controls
/// remain disabled, as in [`Admission`]'s defaults.
#[derive(Debug)]
pub struct Ceiling(
    /// Maximum admitted live bytes, inclusive.
    pub usize,
);

impl Admission for Ceiling {
    fn resize(&mut self, live: usize) -> Result<(), StorageError> {
        self.0
            .checked_sub(live)
            .map(|_| ())
            .ok_or(StorageError::AdmissionFailed)
    }
}

impl<A: Admission + ?Sized> Admission for &mut A {
    fn progress_enabled(&self) -> bool {
        (**self).progress_enabled()
    }
    fn checkpoint(&mut self, units: u64) -> Result<(), StorageError> {
        (**self).checkpoint(units)
    }
    fn resize(&mut self, live: usize) -> Result<(), StorageError> {
        (**self).resize(live)
    }
}
