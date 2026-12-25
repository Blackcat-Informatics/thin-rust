// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The 32-byte digest value.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

use crate::{Lower, decode_32_canonical};

/// A 32-byte digest: the value of every 256-bit content identity (a BLAKE3 or
/// SHA-256 output), rendered as 64 lowercase digits and read back from
/// exactly that form.
///
/// A domain type wraps it to keep one identity from standing in for another
/// (`struct PlanId(Digest32)`); the storage, the rendering and the canonical
/// reading are this type's. The value is 32 bytes and `Copy`. `Display`
/// renders it as [`Lower`] does. Structured inspection reports the code
/// `digest32` and the field `bytes`. Only `to_hex` allocates.
///
/// Equality compares the bytes and does not promise constant time.
///
/// ```
/// use thin_rust_hex::Digest32;
///
/// let digest = Digest32::new([0xab; 32]);
/// assert_eq!(digest.to_string(), "ab".repeat(32));
/// assert_eq!(Digest32::from_hex(&"ab".repeat(32)), Some(digest));
/// assert_eq!(Digest32::from_hex(&"AB".repeat(32)), None);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct Digest32([u8; 32]);

impl StructuredError for Digest32 {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        let Self(bytes) = self;
        visitor.variant("digest32");
        visitor.value(Some("bytes"), ErrorValue::Bytes(bytes));
    }
}

impl Digest32 {
    /// The digest length in bytes.
    pub const LEN: usize = 32;

    /// Wraps 32 digest bytes.
    #[must_use]
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The 32 digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The 32 digest bytes, by value.
    #[must_use]
    pub const fn into_bytes(self) -> [u8; 32] {
        self.0
    }

    /// Reads the canonical rendering: exactly 64 lowercase digits
    /// ([`decode_32_canonical`]). `None` for any other text.
    #[must_use]
    pub fn from_hex(text: &str) -> Option<Self> {
        decode_32_canonical(text).map(Self)
    }

    /// The canonical rendering, 64 lowercase digits, as an owned string:
    /// one allocation. Needs the `std` feature.
    #[cfg(feature = "std")]
    #[must_use]
    pub fn to_hex(&self) -> std::string::String {
        crate::encode(&self.0)
    }
}

impl From<[u8; 32]> for Digest32 {
    fn from(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

impl From<Digest32> for [u8; 32] {
    fn from(digest: Digest32) -> Self {
        digest.0
    }
}

impl AsRef<[u8]> for Digest32 {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl Display for Digest32 {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&Lower(&self.0), f)
    }
}

impl fmt::Debug for Digest32 {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "Digest32({})", Lower(&self.0))
    }
}
