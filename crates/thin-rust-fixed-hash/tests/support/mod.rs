// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What the tests of this crate share.

use core::hash::Hasher;

use thin_rust_fixed_hash::FixedHasher;

/// The hash after one fresh hasher took what `feed` gives it.
pub(crate) fn one(feed: impl FnOnce(&mut FixedHasher)) -> u64 {
    let mut hasher = FixedHasher::default();
    feed(&mut hasher);
    hasher.finish()
}
