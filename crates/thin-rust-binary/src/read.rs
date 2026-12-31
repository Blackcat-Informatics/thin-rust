// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{Direction, Error, Event, Field, Id, Kind, Operand, Order, Position, Value};

pub(super) struct Reader<'a, C> {
    chunks: &'a [&'a [u8]],
    chunk: usize,
    base: u64,
    available_bits: u64,
    work: u64,
    cancelled: C,
}

impl<'a, C: FnMut() -> bool> Reader<'a, C> {
    pub(super) fn new(chunks: &'a [&'a [u8]], work: u64, cancelled: C) -> Result<Self, Error> {
        let mut reader = Self {
            chunks,
            chunk: 0,
            base: 0,
            available_bits: 0,
            work,
            cancelled,
        };
        reader.charge(0)?;
        let mut bytes = 0_u64;
        for chunk in chunks {
            reader.charge(1)?;
            bytes = bytes
                .checked_add(chunk.len() as u64)
                .ok_or(Error::Overflow)?;
        }
        reader.available_bits = bytes.checked_mul(8).ok_or(Error::Overflow)?;
        Ok(reader)
    }

    fn charge(&mut self, cost: u64) -> Result<(), Error> {
        if (self.cancelled)() {
            return Err(Error::Cancelled);
        }
        self.work = self.work.checked_sub(cost).ok_or(Error::Work)?;
        Ok(())
    }

    // The whole run has passed the extent check. Moving either way costs
    // one step per boundary, even for empty chunks with equal start offsets.
    fn byte(&mut self, at: u64) -> Result<u8, Error> {
        self.charge(1)?;
        while at < self.base {
            self.charge(1)?;
            self.chunk -= 1;
            self.base -= self.chunks[self.chunk].len() as u64;
        }
        loop {
            let chunk = self.chunks[self.chunk];
            let relative = at - self.base;
            if relative < chunk.len() as u64 {
                return Ok(chunk[usize::try_from(relative).map_err(|_too_large| Error::Overflow)?]);
            }
            self.charge(1)?;
            self.base += chunk.len() as u64;
            self.chunk += 1;
        }
    }

    fn integer(&mut self, mut at: u64, bits: u8, order: Order) -> Result<u64, Error> {
        let mut used = 0;
        let mut value = 0;
        while used < bits {
            let byte = u64::from(self.byte(at / 8)?);
            let skip = u8::try_from(at % 8).map_err(|_too_large| Error::Overflow)?;
            let take = (8 - skip).min(bits - used);
            let mask = (1 << take) - 1;
            match order {
                Order::Little => value |= ((byte >> skip) & mask) << used,
                Order::Big => value = (value << take) | ((byte >> (8 - skip - take)) & mask),
            }
            used += take;
            at += u64::from(take);
        }
        Ok(value)
    }

    fn read(&mut self, start: u64, kind: Kind<'_>) -> Result<Value, Error> {
        match kind {
            Kind::Unsigned { bits, order } => self.integer(start, bits, order).map(Value::Unsigned),
            Kind::Region(_) => Ok(Value::Region),
            Kind::Exact(bytes) => {
                for (i, expected) in bytes.iter().enumerate() {
                    let at = start / 8 + i as u64;
                    if self.byte(at)? != *expected {
                        return Err(Error::Mismatch(at));
                    }
                }
                Ok(Value::Exact)
            }
        }
    }

    fn lookup(&mut self, prior: &[Event], id: Id) -> Result<u64, Error> {
        self.charge(u64::from(prior.len().bit_width()) + 1)?;
        let index = prior
            .binary_search_by_key(&id, |event| event.id)
            .map_err(|_insertion_index| Error::Missing(id))?;
        match prior[index].value {
            Value::Unsigned(value) => Ok(value),
            Value::Region | Value::Exact => Err(Error::NotInteger(id)),
        }
    }

    fn extent(&self, end_bit: u64) -> Result<(), Error> {
        if end_bit > self.available_bits {
            return Err(Error::Truncated {
                end_bit,
                available_bits: self.available_bits,
            });
        }
        Ok(())
    }

    fn offset(&mut self, index: usize, at: Position, prior: &[Event]) -> Result<u64, Error> {
        match at {
            Position::Bit(bit) => Ok(bit),
            Position::Relative {
                origin_bytes,
                distance,
                direction,
                alignment,
            } => {
                self.extent(origin_bytes.checked_mul(8).ok_or(Error::Overflow)?)?;
                let delta = self.lookup(prior, distance)?;
                let target = match direction {
                    Direction::Forward => origin_bytes.checked_add(delta),
                    Direction::Backward => origin_bytes.checked_sub(delta),
                }
                .ok_or(Error::Overflow)?;
                if alignment == 0 || !target.is_multiple_of(alignment) {
                    return Err(Error::Alignment(index));
                }
                target.checked_mul(8).ok_or(Error::Overflow)
            }
        }
    }

    pub(super) fn run(
        &mut self,
        field: usize,
        declaration: &Field<'_>,
        prior: &[Event],
        room: &mut [Event],
    ) -> Result<usize, Error> {
        self.charge(1)?;
        if let Some(guard) = declaration.guard
            && self.lookup(prior, guard.source)? & guard.mask != guard.expected
        {
            return Ok(0);
        }
        let count = match declaration.count {
            Operand::Literal(n) => n,
            Operand::Earlier(id) => self.lookup(prior, id)?,
        };
        if count == 0 {
            return Ok(0);
        }
        let mut start_bit = self.offset(field, declaration.at, prior)?;
        let width_bits = width(field, start_bit, declaration.kind)?;
        let length = width_bits.checked_mul(count).ok_or(Error::Overflow)?;
        self.extent(start_bit.checked_add(length).ok_or(Error::Overflow)?)?;
        let size = usize::try_from(count).map_err(|_too_large| Error::Capacity(field))?;
        let slots = room.get_mut(..size).ok_or(Error::Capacity(field))?;
        for (index, slot) in slots.iter_mut().enumerate() {
            self.charge(1)?;
            *slot = Event {
                id: Id {
                    field,
                    index: index as u64,
                },
                start_bit,
                width_bits,
                value: self.read(start_bit, declaration.kind)?,
            };
            start_bit += width_bits;
        }
        Ok(size)
    }
}

fn width(field: usize, start: u64, kind: Kind<'_>) -> Result<u64, Error> {
    match kind {
        Kind::Unsigned {
            bits: bits @ 1..=64,
            ..
        } => Ok(u64::from(bits)),
        Kind::Region(bits) if bits > 0 => Ok(bits),
        Kind::Exact(_) if !start.is_multiple_of(8) => Err(Error::Alignment(field)),
        Kind::Exact(bytes) if !bytes.is_empty() => {
            (bytes.len() as u64).checked_mul(8).ok_or(Error::Overflow)
        }
        _ => Err(Error::Width(field)),
    }
}
