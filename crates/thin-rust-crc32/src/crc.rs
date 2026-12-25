// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The streaming state.

use core::fmt;

use crate::Crc32Backend;
use crate::kernel::Crc32Update;

const INIT: u32 = 0xFFFF_FFFF;
const XOROUT: u32 = 0xFFFF_FFFF;

/// A CRC-32/ISO-HDLC over the bytes it has absorbed.
///
/// However the input is split over calls of [`update`](Self::update), the
/// result is that of [`checksum`](Self::checksum) over the whole. A copy
/// continues on its own, so it serves for the checksum of a prefix. No method
/// allocates or panics.
///
/// ```
/// use thin_rust_crc32::Crc32;
///
/// let mut crc = Crc32::new();
/// crc.update(b"header");
/// let header = crc.finalize();
/// crc.update(b"body");
/// assert_eq!(header, Crc32::checksum(b"header"));
/// assert_eq!(crc.finalize(), Crc32::checksum(b"headerbody"));
/// ```
#[derive(Clone, Copy)]
pub struct Crc32 {
    register: u32,
    backend: Crc32Backend,
    update: Crc32Update,
}

impl Crc32 {
    /// A CRC over no bytes yet, on [`Crc32Backend::selected`].
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        let (backend, update) = Crc32Backend::selected_update();
        Self::on(backend, update)
    }

    pub(crate) const fn on(backend: Crc32Backend, update: Crc32Update) -> Self {
        Self {
            register: INIT,
            backend,
            update,
        }
    }

    /// The CRC-32 of `data`.
    ///
    /// ```
    /// # use thin_rust_crc32::Crc32;
    /// assert_eq!(Crc32::checksum(b""), 0);
    /// ```
    #[must_use]
    pub fn checksum(data: &[u8]) -> u32 {
        let (_, update) = Crc32Backend::selected_update();
        update(INIT, data) ^ XOROUT
    }

    /// Absorbs the next bytes.
    #[inline]
    pub fn update(&mut self, data: &[u8]) {
        self.register = (self.update)(self.register, data);
    }

    /// The CRC of everything absorbed. The state is a copy and can absorb more.
    #[inline]
    #[must_use]
    pub const fn finalize(self) -> u32 {
        self.register ^ XOROUT
    }

    /// Returns to a CRC over no bytes, on the same path.
    #[inline]
    pub const fn reset(&mut self) {
        self.register = INIT;
    }
}

/// [`Crc32::new`].
impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

/// Shows the CRC so far and the path.
impl fmt::Debug for Crc32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Crc32")
            .field("value", &format_args!("{:#010x}", self.finalize()))
            .field("backend", &self.backend)
            .finish_non_exhaustive()
    }
}
