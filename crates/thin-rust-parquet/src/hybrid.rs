// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The coding that mixes run lengths with bit packing, which holds levels and booleans.

/// The widest value that is coded: a level of the deepest schema, which has two levels for
/// each of its fields at most.
const WIDEST: u32 = 8;
const _: () = assert!(2 * crate::limits::MAX_DEPTH < 1 << WIDEST);

#[derive(Clone, Copy, Debug)]
enum Run<'a> {
    /// One value, `left` more times.
    Repeated { value: u32, left: u64 },
    /// Values packed from the low bit of each byte, of which `left` remain. `group` holds
    /// those of the group of eight that is begun, and `bytes` the groups after it.
    Packed {
        bytes: &'a [u8],
        group: u64,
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
    #[inline]
    pub(crate) fn next(&mut self) -> Option<u32> {
        loop {
            match &mut self.run {
                Run::Repeated { value, left } if *left > 0 => {
                    *left -= 1;
                    return Some(*value);
                }
                Run::Packed { bytes, group, left } if *left > 0 => {
                    if left.is_multiple_of(8) {
                        (*group, *bytes) = load(bytes, self.width);
                    }
                    let [low, ..] = group.to_le_bytes();
                    *group >>= self.width;
                    *left -= 1;
                    return Some(u32::from(low) & ((1 << self.width) - 1));
                }
                _ => {
                    // A short run of one value has one byte for its header and one for its
                    // value, and is taken without the general form.
                    if let &[header @ 2..0x80, value, ref rest @ ..] = self.rest
                        && header & 1 == 0
                        && u32::from(value) >> self.width == 0
                    {
                        self.rest = rest;
                        self.run = Run::Repeated {
                            value: u32::from(value),
                            left: u64::from(header >> 1) - 1,
                        };
                        return Some(u32::from(value));
                    }
                    self.run = self.read_run()?;
                }
            }
        }
    }

    /// Whether nothing is left but what fills the last group of eight packed values.
    pub(crate) const fn spent(&self) -> bool {
        self.rest.is_empty()
            && match self.run {
                Run::Repeated { left, .. } => left == 0,
                Run::Packed { left, .. } => left < 8,
            }
    }

    fn read_run(&mut self) -> Option<Run<'a>> {
        let header = self.varint()?;
        let count = header >> 1;
        // A run of no value would be work that no limit counts.
        if count == 0 {
            return None;
        }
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
            group: 0,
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

/// The next group of eight values of `width` bits, and the bytes after it. A group has one
/// byte for each bit of the width, so it fits 64 bits.
fn load(bytes: &[u8], width: u32) -> (u64, &[u8]) {
    let (taken, rest) = bytes
        .split_at_checked(width as usize)
        .unwrap_or((bytes, &[]));
    let group = taken
        .iter()
        .rev()
        .fold(0, |group, &byte| group << 8 | u64::from(byte));
    (group, rest)
}

#[cfg(test)]
mod tests {
    use super::{Hybrid, WIDEST};
    use alloc::vec::Vec;

    /// Groups of eight `values`, packed one bit at a time.
    fn packed(values: &[u32], width: u32) -> Vec<u8> {
        let mut bytes = alloc::vec![0; values.len() / 8 * width as usize];
        for (at, value) in values.iter().enumerate() {
            for bit in 0..width as usize {
                let to = at * width as usize + bit;
                bytes[to / 8] |= u8::from(value >> bit & 1 == 1) << (to % 8);
            }
        }
        bytes
    }

    #[test]
    fn packed_groups_and_runs_of_every_width_give_their_values() {
        for width in 1..=WIDEST {
            let most = (1 << width) - 1;
            let groups: Vec<u32> = (0..24).map(|at| at * 37 % (most + 1)).collect();
            // Three packed groups, a run of one, a run of 200 and one more packed group.
            let mut section = alloc::vec![3 << 1 | 1];
            section.extend(packed(&groups, width));
            let widest = u8::try_from(most).unwrap();
            section.extend([1 << 1, widest, 0x90, 0x03, 1, 1 << 1 | 1]);
            section.extend(packed(&groups[..8], width));

            let mut values = Hybrid::new(&section, width);
            let read: Vec<u32> = core::iter::from_fn(|| values.next()).collect();
            let mut expected = groups.clone();
            expected.push(most);
            expected.extend([1; 200]);
            expected.extend(&groups[..8]);
            assert_eq!(read, expected, "width {width}");
            assert!(values.spent());
        }
    }

    #[test]
    fn a_run_of_a_value_wider_than_its_section_is_refused() {
        for width in 1..WIDEST {
            let wide = 1 << width;
            assert_eq!(Hybrid::new(&[1 << 1, wide], width).next(), None);
            assert_eq!(Hybrid::new(&[0x90, 0x03, wide], width).next(), None);
        }
    }
}
