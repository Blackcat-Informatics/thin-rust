// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The coding that mixes run lengths with bit packing, which holds levels and booleans.

/// The widest value that is coded: a level of the deepest schema.
const WIDEST: u32 = 16;

#[derive(Clone, Copy, Debug)]
enum Run<'a> {
    /// One value, `left` more times.
    Repeated { value: u32, left: u64 },
    /// Values packed from the low bit of each byte, of which `left` remain from `bit`.
    Packed {
        bytes: &'a [u8],
        bit: usize,
        left: u64,
    },
}

/// The values of one coded section.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hybrid<'a> {
    rest: &'a [u8],
    width: u32,
    run: Run<'a>,
}

impl<'a> Hybrid<'a> {
    /// The values of `section`, each of `width` bits.
    pub(crate) const fn new(section: &'a [u8], width: u32) -> Self {
        Self {
            rest: section,
            width: if width > WIDEST { WIDEST } else { width },
            run: Run::Repeated { value: 0, left: 0 },
        }
    }

    /// The next value, or `None` where the section holds no more.
    pub(crate) fn next(&mut self) -> Option<u32> {
        loop {
            match &mut self.run {
                Run::Repeated { value, left } if *left > 0 => {
                    *left -= 1;
                    return Some(*value);
                }
                Run::Packed { bytes, bit, left } if *left > 0 => {
                    let value = unpack(bytes, *bit, self.width);
                    *bit += self.width as usize;
                    *left -= 1;
                    return Some(value);
                }
                _ => self.run = self.read_run()?,
            }
        }
    }

    fn read_run(&mut self) -> Option<Run<'a>> {
        let header = self.varint()?;
        let count = header >> 1;
        if header & 1 == 0 {
            let size = self.width.div_ceil(8) as usize;
            let (stored, rest) = self.rest.split_at_checked(size)?;
            self.rest = rest;
            let value = stored
                .iter()
                .rev()
                .fold(0, |value, &byte| (value << 8) | u32::from(byte));
            // A value wider than the section states is not valid.
            return (value >> self.width == 0).then_some(Run::Repeated { value, left: count });
        }
        // A run of packed values holds groups of eight, of one byte for each bit of width.
        let size = usize::try_from(count)
            .ok()?
            .checked_mul(self.width as usize)?;
        let (bytes, rest) = self.rest.split_at_checked(size)?;
        self.rest = rest;
        Some(Run::Packed {
            bytes,
            bit: 0,
            left: count.checked_mul(8)?,
        })
    }

    fn varint(&mut self) -> Option<u64> {
        let mut value = 0_u64;
        for shift in (0..35).step_by(7) {
            let (&byte, rest) = self.rest.split_first()?;
            self.rest = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }
}

/// The value of `width` bits from bit `bit`. A value of 16 bits and its start within a
/// byte lie within three bytes.
fn unpack(bytes: &[u8], bit: usize, width: u32) -> u32 {
    let mut window = [0; 4];
    for (to, from) in window.iter_mut().zip(bytes.iter().skip(bit / 8)) {
        *to = *from;
    }
    (u32::from_le_bytes(window) >> (bit % 8)) & ((1 << width) - 1)
}
