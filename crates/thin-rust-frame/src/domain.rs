// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Domain separation: the type of the text that names a family of preimages.

/// The text that names one family of preimages.
///
/// Two structures hashed with one digest function can have equal preimages. A
/// caller that starts each preimage with the domain of its structure keeps the
/// digests of the two apart. A `Domain` is that text and nothing else: it adds
/// no frame, hash or version of its own.
///
/// The caller keeps three rules, which the type cannot check:
///
/// - **One layout for each domain.** Two layouts have two domains, also where
///   their fields are the same today.
/// - **No domain begins another one.** Frame the domain as the first field of
///   the preimage, and this follows for any two different domains. Where a
///   format puts the bare bytes first, no domain may be a prefix of another.
/// - **A domain in use keeps its bytes.** They are part of every digest made
///   under it. A changed layout takes a new domain.
///
/// ```
/// use thin_rust_frame::{Domain, frame_le_with};
///
/// const RECORD: Domain = Domain::new(b"example/record/v1");
///
/// let mut preimage = Vec::new();
/// frame_le_with(RECORD.as_bytes(), &mut |part| preimage.extend_from_slice(part));
/// assert_eq!(preimage, b"\x11\0\0\0\0\0\0\0example/record/v1");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Domain(&'static str);

impl Domain {
    /// The domain of exactly these bytes. No terminator, separator or length
    /// is added.
    ///
    /// # Panics
    ///
    /// When `bytes` is not UTF-8. A domain is text, so that a specification can
    /// print it. A constant that is not UTF-8 does not build:
    ///
    /// ```compile_fail
    /// use thin_rust_frame::Domain;
    /// const BROKEN: Domain = Domain::new(b"example/\xff/v1");
    /// assert!(!BROKEN.is_empty());
    /// ```
    #[must_use]
    #[expect(
        clippy::panic,
        reason = "a domain that is no text is a fault of the caller, which a constant reports at compile time"
    )]
    pub const fn new(bytes: &'static [u8]) -> Self {
        match core::str::from_utf8(bytes) {
            Ok(text) => Self(text),
            Err(_) => panic!("a hash domain is UTF-8 text"),
        }
    }

    /// The bytes of the domain, as they were given.
    #[must_use]
    pub const fn as_bytes(self) -> &'static [u8] {
        self.0.as_bytes()
    }

    /// The same bytes as text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// The number of bytes in the domain.
    #[must_use]
    pub const fn len(self) -> usize {
        self.0.len()
    }

    /// Whether the domain has no bytes. Such a domain separates nothing where
    /// it is not framed.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0.is_empty()
    }
}

impl AsRef<[u8]> for Domain {
    fn as_ref(&self) -> &[u8] {
        self.0.as_bytes()
    }
}
