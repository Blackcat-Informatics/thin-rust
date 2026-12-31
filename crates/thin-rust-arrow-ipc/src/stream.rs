// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The messages of a stream: one schema, then record batches.

use alloc::vec::Vec;

use crate::batch::{Batch, read_batch};
use crate::error::ArrowError;
use crate::flatbuffer::{Buffer, Table};
use crate::limits::{LimitKind, Limits, Meter, wide};
use crate::schema::{Schema, reserve};
use crate::values::ArrayRecord;

const CONTINUATION: [u8; 4] = [0xff; 4];
const FILE_MAGIC: &[u8] = b"ARROW1";

/// How a stream must end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ending {
    /// With the end-of-stream marker. A stream that was cut anywhere is refused.
    Marker,
    /// With the marker, or with the end of the input after a complete message. The
    /// format allows both. A stream that was cut between two messages then reads as a
    /// shorter stream.
    MarkerOrInputEnd,
}

/// One message without its frame.
struct Message<'a> {
    kind: u8,
    table: Table<'a>,
    header: Table<'a>,
    body: &'a [u8],
    body_offset: usize,
    end: usize,
}

/// Reads one record batch at a time from a stream that is in memory.
///
/// ```
/// use thin_rust_arrow_ipc::{ArrowError, Ending, Limits, StreamReader, Values};
///
/// fn sum(stream: &[u8], limits: Limits) -> Result<i64, ArrowError> {
///     let mut reader = StreamReader::new(stream, limits, Ending::Marker)?;
///     let mut sum = 0;
///     while let Some(batch) = reader.next_batch()? {
///         for column in batch.columns() {
///             if let Values::I64(values) = column.values() {
///                 let valid = (0..column.len()).filter(|&row| column.is_valid(row));
///                 sum += valid.filter_map(|row| values.get(row)).sum::<i64>();
///             }
///         }
///     }
///     Ok(sum)
/// }
/// ```
#[derive(Debug)]
pub struct StreamReader<'a> {
    input: &'a [u8],
    position: usize,
    ending: Ending,
    meter: Meter,
    schema: Schema<'a>,
    arrays: Vec<ArrayRecord<'a>>,
    state: State,
}

#[derive(Clone, Copy, Debug)]
enum State {
    Reading,
    Ended,
    Refused(ArrowError),
}

impl<'a> StreamReader<'a> {
    /// Reads the schema, and nothing after it.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the input does not start with a valid schema message, or when
    /// the schema exceeds a limit.
    pub fn new(input: &'a [u8], limits: Limits, ending: Ending) -> Result<Self, ArrowError> {
        let mut meter = Meter::new(limits);
        let (schema, position) = first_message(input, &mut meter, true)?;
        let mut arrays = Vec::new();
        reserve(
            &mut arrays,
            schema.records.len(),
            schema.reserved(),
            limits.memory_bytes,
            0,
        )?;
        Ok(Self {
            input,
            position,
            ending,
            meter,
            schema,
            arrays,
            state: State::Reading,
        })
    }

    /// The schema of every batch.
    #[must_use]
    pub const fn schema(&self) -> &Schema<'a> {
        &self.schema
    }

    /// Reads and checks the next batch, or gives none after the last one.
    ///
    /// Every value of the batch is checked before the batch is returned. The next call
    /// uses the storage of this batch again.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the next message is not a valid record batch of the schema,
    /// or when it exceeds a limit. Each later call then gives the same refusal.
    pub fn next_batch(&mut self) -> Result<Option<Batch<'_, 'a>>, ArrowError> {
        match self.state {
            State::Reading => {}
            State::Ended => return Ok(None),
            State::Refused(error) => return Err(error),
        }
        match self.advance() {
            Ok(Some((metadata, rows))) => Ok(Some(Batch::new(
                &self.schema.records,
                &self.arrays,
                metadata,
                rows,
            ))),
            Ok(None) => {
                self.state = State::Ended;
                Ok(None)
            }
            Err(error) => {
                self.state = State::Refused(error);
                Err(error)
            }
        }
    }

    fn advance(&mut self) -> Result<Option<(crate::Metadata<'a>, usize)>, ArrowError> {
        let offset = self.position;
        if offset == self.input.len() && self.ending == Ending::MarkerOrInputEnd {
            return Ok(None);
        }
        if offset == self.input.len() {
            return Err(ArrowError::MissingEnd { offset });
        }
        let Some(message) = read_message(self.input, offset, true)? else {
            // The marker has eight bytes.
            let offset = offset + 8;
            if offset != self.input.len() {
                return Err(ArrowError::Trailing { offset });
            }
            return Ok(None);
        };
        let records = &self.schema.records;
        if let Some(field) = records.iter().position(|field| field.dictionary.is_some())
            && matches!(message.kind, 2 | 3)
        {
            return Err(ArrowError::UnsupportedDictionary { field });
        }
        if message.kind != 3 {
            return Err(ArrowError::UnexpectedMessage {
                offset,
                kind: message.kind,
            });
        }
        if let Some(field) = records
            .iter()
            .position(|field| !field.data_type.is_decoded())
        {
            return Err(ArrowError::UnsupportedType { field });
        }
        let metadata = crate::Metadata::read(&message.table, 4, &mut self.meter)?;
        let rows = read_batch(
            &message.header,
            message.body,
            message.body_offset,
            records,
            &mut self.arrays,
            &mut self.meter,
        )?;
        self.position = message.end;
        Ok(Some((metadata, rows)))
    }
}

/// Reads a schema that is stored alone as one message, as in the metadata of a Parquet
/// file. An end-of-stream marker can follow it. The size of the metadata need not be a
/// multiple of 8, which a stream requires.
///
/// Of the limits, those for the input, memory, depth, fields, text and work apply.
///
/// # Errors
///
/// [`ArrowError`] when the input is not one valid schema message, or when the schema
/// exceeds a limit.
pub fn read_schema(input: &[u8], limits: Limits) -> Result<Schema<'_>, ArrowError> {
    let (schema, offset) = first_message(input, &mut Meter::new(limits), false)?;
    match input.get(offset..) {
        None | Some([] | [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]) => Ok(schema),
        Some(_) => Err(ArrowError::Trailing { offset }),
    }
}

/// Reads the schema message at the start of the input, and gives its end.
fn first_message<'a>(
    input: &'a [u8],
    meter: &mut Meter,
    padded: bool,
) -> Result<(Schema<'a>, usize), ArrowError> {
    let limit = meter.limits.input_bytes;
    if input.len() > limit {
        return Err(ArrowError::Limit {
            kind: LimitKind::Input,
            limit: wide(limit),
            offset: limit,
        });
    }
    if input.starts_with(FILE_MAGIC) {
        return Err(ArrowError::FileFormat);
    }
    let unexpected = |kind| ArrowError::UnexpectedMessage { offset: 0, kind };
    let message = read_message(input, 0, padded)?.ok_or(unexpected(0))?;
    if message.kind != 1 || !message.body.is_empty() {
        return Err(unexpected(message.kind));
    }
    // The pairs of the message itself have no place in a schema, but they are checked.
    crate::Metadata::read(&message.table, 4, meter)?;
    Ok((Schema::read(&message.header, meter)?, message.end))
}

/// Reads the frame and the metadata of the message at `offset`, or gives none for the
/// end-of-stream marker.
/// A stored schema may leave its metadata unpadded, as writers of Parquet metadata do.
/// `padded` requires a multiple of 8, as a stream does.
fn read_message(
    input: &[u8],
    offset: usize,
    padded: bool,
) -> Result<Option<Message<'_>>, ArrowError> {
    let truncated = |offset| ArrowError::Truncated { offset };
    let frame = input.get(offset..).unwrap_or_default();
    let (continuation, frame) = frame.split_first_chunk::<4>().ok_or(truncated(offset))?;
    if *continuation != CONTINUATION {
        return Err(ArrowError::MissingContinuation { offset });
    }
    let (size, rest) = frame
        .split_first_chunk::<4>()
        .ok_or(truncated(offset + 4))?;
    let size = usize::try_from(i32::from_le_bytes(*size))
        .map_err(|_| ArrowError::MalformedMetadata { offset: offset + 4 })?;
    if size == 0 {
        return Ok(None);
    }
    if padded && !size.is_multiple_of(8) {
        return Err(ArrowError::Misaligned { offset });
    }
    let start = offset + 8;
    let (metadata, rest) = rest.split_at_checked(size).ok_or(truncated(start))?;
    let table = Buffer::new(metadata, start).root()?;
    let version = table.i16(0, 0)?;
    if !matches!(version, 3 | 4) {
        return Err(ArrowError::UnsupportedVersion { offset, version });
    }
    let malformed = ArrowError::MalformedMetadata {
        offset: table.offset(),
    };
    let length = table.i64(3)?;
    if length < 0 {
        return Err(malformed);
    }
    if length % 8 != 0 {
        return Err(ArrowError::Misaligned { offset });
    }
    let body_offset = start + size;
    let body = usize::try_from(length)
        .ok()
        .and_then(|length| rest.get(..length))
        .ok_or(truncated(body_offset))?;
    Ok(Some(Message {
        kind: table.u8(1)?,
        table,
        header: table.table(2)?.ok_or(malformed)?,
        body,
        body_offset,
        end: body_offset + body.len(),
    }))
}
