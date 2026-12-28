// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The streaming state.

use core::fmt;

use crate::Crc32Backend;
use crate::kernel::Crc32Update;

const INIT: u32 = 0xFFFF_FFFF;
const XOROUT: u32 = 0xFFFF_FFFF;

// Both x86-64 kernels use the tables below one 16-byte fold. Take that
// path before resolving the kernel. Arm can use instructions even for one byte.
#[inline]
fn update_register(register: u32, data: &[u8], resolve: impl FnOnce() -> Crc32Update) -> u32 {
    #[cfg(target_arch = "x86_64")]
    if data.len() < 16 {
        return crate::portable::update(register, data);
    }
    resolve()(register, data)
}

// Multiply a reflected register by a polynomial in ordinary coefficient
// order. A right shift of the register multiplies by x modulo the generator.
const fn advance(mut register: u32, mut factor: u32) -> u32 {
    let mut result = 0;
    while factor != 0 {
        if factor & 1 != 0 {
            result ^= register;
        }
        register = (register >> 1) ^ (crate::portable::REFLECTED & (register & 1).wrapping_neg());
        factor >>= 1;
    }
    result
}

// One factor for each bit in the byte count. Start at x^8 and square
// modulo the polynomial, so no intermediate bit count has to fit in u64.
static BYTE_POWERS: [u32; 64] = {
    let mut powers = [0; 64];
    let mut power = 1_u32 << 8;
    let mut i = 0;
    while i < powers.len() {
        powers[i] = power;
        power = advance(power.reverse_bits(), power).reverse_bits();
        i += 1;
    }
    powers
};

/// A reusable shift for joining CRC-32 checksums of fixed-size suffixes.
/// Keeps 512 bytes inline and allocates nothing. Use [`Crc32::combine`]
/// for a single join or a shorter final part.
#[derive(Clone, Debug)]
pub struct Crc32Combiner {
    shifts: [[u32; 16]; 8],
}

impl Crc32Combiner {
    /// Prepare for suffixes of exactly `right_len` bytes, including zero.
    #[must_use]
    pub fn new(right_len: u64) -> Self {
        // Advancing the high bit gives the shift for the first reflected
        // coefficient. Each following bit is one more multiplication by x.
        let mut bit = Crc32::combine(1 << 31, 0, right_len);
        let mut shifts = [[0; 16]; 8];
        for row in shifts.iter_mut().rev() {
            for mask in [8, 4, 2, 1] {
                for i in (0..16).step_by(2 * mask) {
                    row[i + mask] = row[i] ^ bit;
                }
                bit = advance(bit, 2);
            }
        }
        Self { shifts }
    }

    /// Combine finalized checksums in order. The left part may have any
    /// length. The right part must have the length given to [`Self::new`].
    /// Supply zero for the checksum of an empty part.
    #[must_use]
    #[inline]
    pub fn combine(&self, left: u32, right: u32) -> u32 {
        let mut result = right;
        for (i, row) in self.shifts.iter().enumerate() {
            result ^= row[((left >> (4 * i)) & 15) as usize];
        }
        result
    }
}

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
        update_register(INIT, data, || Crc32Backend::selected_update().1) ^ XOROUT
    }

    /// Combine the finalized checksums of consecutive byte strings in order.
    /// `right_len` is the length in bytes of the second string. Supply zero
    /// for both its checksum and length when it is empty. Work is bounded by
    /// the number of bits in the length. No original bytes are needed.
    ///
    /// ```
    /// # use thin_rust_crc32::Crc32;
    /// let left = Crc32::checksum(b"123");
    /// let right = Crc32::checksum(b"456789");
    /// assert_eq!(Crc32::combine(left, right, 6), 0xcbf4_3926);
    /// ```
    #[must_use]
    pub fn combine(mut left: u32, right: u32, mut right_len: u64) -> u32 {
        // INIT and XOROUT are equal. The initial register of the right
        // part cancels the complement in the finalized left part.
        while right_len != 0 {
            left = advance(left, BYTE_POWERS[right_len.trailing_zeros() as usize]);
            right_len &= right_len - 1;
        }
        left ^ right
    }

    /// Absorbs the next bytes.
    #[inline]
    pub fn update(&mut self, data: &[u8]) {
        self.register = update_register(self.register, data, || self.update);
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
