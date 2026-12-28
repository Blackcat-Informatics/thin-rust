// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Fallible shared ownership of original native diagnostic causes.

use alloc::boxed::Box;
#[cfg(feature = "std")]
use alloc::string::{String, ToString};
#[cfg(feature = "std")]
use core::error::Error;
#[cfg(feature = "std")]
use std::sync::OnceLock;

use thin_rust_error::NativeError;

use crate::{Memory, Resident, SharedOwned, StorageError};

/// An independently admitted original native cause, shared without payload copies.
pub type NativeCause = SharedOwned<Box<dyn NativeError>>;

/// An admitted original standard error with shared lazy presentation.
///
/// The error retains its concrete type for standard error-chain downcasting.
/// This owner claims no structured inspection protocol for the original error.
#[cfg(feature = "std")]
#[derive(Clone)]
pub struct StandardCause {
    owner: SharedOwned<StandardPayload>,
}

#[cfg(feature = "std")]
struct StandardPayload {
    error: Box<dyn Error + Send + Sync>,
    type_name: &'static str,
    presentation: OnceLock<String>,
}

#[cfg(feature = "std")]
impl core::fmt::Debug for StandardCause {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("StandardCause")
            .field("type_name", &self.owner.type_name)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "std")]
impl StandardCause {
    /// Borrow the original concrete error without rendering or copying it.
    #[must_use]
    pub fn error(&self) -> &(dyn Error + Send + Sync + 'static) {
        self.owner.error.as_ref()
    }

    /// A diagnostic type breadcrumb, not a stable semantic identifier.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        self.owner.type_name
    }

    /// Whether both handles share one original retained payload and cache.
    #[must_use]
    pub fn shares_owner(&self, other: &Self) -> bool {
        core::ptr::eq(self.owner.as_ref(), other.owner.as_ref())
    }

    /// Render once when presentation is requested; clones share that snapshot.
    ///
    /// This is an infallible presentation boundary, like `Error::to_string`.
    /// Its string allocation follows the resident presentation policy; capture,
    /// cloning and type inspection never invoke it.
    #[must_use]
    pub fn presentation(&self) -> &str {
        self.owner
            .presentation
            .get_or_init(|| self.owner.error.to_string())
    }
}

/// Retain an original native failure without copying or rendering its payload.
///
/// The erased payload and shared owner use the common fallible allocation path.
/// Copies retain this owner without copying its payload.
///
/// # Errors
/// Returns the original allocation refusal before publishing a partial owner.
pub fn retain_native_cause(cause: impl NativeError + 'static) -> Result<NativeCause, StorageError> {
    retain_cause(cause, |cause| cause as Box<dyn NativeError>)
}

/// Retain a standard error without rendering it or strengthening its protocol.
///
/// Copies share both the concrete error and its first presentation snapshot.
///
/// ```
/// use thin_rust_allocation::retain_standard_cause;
///
/// let cause = retain_standard_cause("x".parse::<u8>().unwrap_err())?;
/// let copy = cause.clone();
/// assert!(cause.shares_owner(&copy));
/// assert!(copy.error().is::<std::num::ParseIntError>());
/// assert_eq!(copy.presentation(), "invalid digit found in string");
/// # Ok::<(), thin_rust_allocation::StorageError>(())
/// ```
///
/// # Errors
/// Returns the original storage refusal before publishing a partial owner.
#[cfg(feature = "std")]
pub fn retain_standard_cause(
    cause: impl Error + Send + Sync + 'static,
) -> Result<StandardCause, StorageError> {
    Ok(StandardCause {
        owner: retain_cause(cause, |cause| StandardPayload {
            type_name: core::any::type_name_of_val(cause.as_ref()),
            error: cause,
            presentation: OnceLock::new(),
        })?,
    })
}

fn retain_cause<E: Send + Sync + 'static, V: Send + Sync + 'static>(
    cause: E,
    erase: impl FnOnce(Box<E>) -> V,
) -> Result<SharedOwned<V>, StorageError> {
    let mut resident = Resident;
    let mut memory = Memory::new(&mut resident);
    let cause = memory.boxed(cause)?;
    memory.add_bytes(SharedOwned::<V>::allocation_layout::<Resident>().size())?;
    SharedOwned::try_from_admitted(erase(cause), Resident)
        .map_err(|_| StorageError::AllocationFailed)
}
