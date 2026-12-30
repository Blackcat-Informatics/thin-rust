// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stored scalar of a signing key, and the stack of the calls that use it.

use core::hint::black_box;
use core::sync::atomic::{Ordering, compiler_fence};

use crate::limbs::{self, Limbs};

/// A secret scalar, overwritten where it lies when it is dropped.
pub(crate) struct Scalar(pub(crate) Limbs);

impl Scalar {
    fn wipe(&mut self) {
        self.0 = limbs::ZERO;
        black_box(&mut self.0);
        compiler_fence(Ordering::SeqCst);
    }
}

impl Drop for Scalar {
    fn drop(&mut self) {
        self.wipe();
    }
}

/// The size of the cover in bytes.
pub(crate) const COVERED: usize = if cfg!(debug_assertions) {
    64 << 10
} else {
    16 << 10
};

#[cfg(test)]
mod tests {
    use super::{Scalar, limbs};

    /// Nothing of a key is left in its storage after the overwriting.
    #[test]
    fn wiping_leaves_nothing_of_a_scalar() {
        let mut scalar = Scalar([!0; limbs::N]);
        scalar.wipe();
        assert_eq!(scalar.0, limbs::ZERO);
    }
}
