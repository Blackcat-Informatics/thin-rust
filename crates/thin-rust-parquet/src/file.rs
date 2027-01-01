// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The footer of a file: its schema, its row groups and its metadata.

use alloc::vec::Vec;

use thin_rust_base64::{Base64Error, Whitespace, decode_to_slice, decoded_len};

use crate::column::{ColumnReader, Path, Start};
use crate::error::ParquetError;
use crate::limits::{LimitKind, Limits, Meter, Total, wide};
use crate::page::Shape;
use crate::schema::{Fields, Schema};
use crate::thrift::{Decoder, Kind};

const MAGIC: &[u8] = b"PAR1";
/// The magic number of a file whose footer is encrypted.
const ENCRYPTED: &[u8] = b"PARE";
/// The key under which a writer of Arrow stores the schema of a table.
const ARROW_SCHEMA: &str = "ARROW:schema";

/// Where one column of one row group is stored.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chunk {
    /// The first byte of its first page.
    pub(crate) start: usize,
    /// The bytes of all its pages.
    pub(crate) length: usize,
    /// The slots of the column in the row group.
    pub(crate) slots: u64,
    /// The number of the codec of its pages.
    pub(crate) codec: i32,
}

/// A Parquet file, whose footer is read and whose values are not.
///
/// [`ParquetFile::open`] reads the schema, the places of the row groups and the metadata,
/// so that a caller can refuse a file by its columns before any page is read.
#[derive(Debug)]
pub struct ParquetFile<'a> {
    bytes: &'a [u8],
    meter: Meter,
    schema: Schema<'a>,
    rows: u64,
    /// The rows of each row group.
    groups: Vec<u64>,
    /// One chunk for each column of each row group.
    chunks: Vec<Chunk>,
    metadata: Vec<(&'a str, Option<&'a str>)>,
    /// The encoded Arrow schema of the metadata.
    arrow_schema: Option<&'a str>,
}

/// A position in the footer with the type of the field that starts there.
type Place<'a> = Option<(Decoder<'a>, Kind)>;

impl<'a> ParquetFile<'a> {
    /// Reads the footer of the file in `bytes`.
    ///
    /// # Errors
    ///
    /// [`ParquetError`] where the input is not a Parquet file, where its footer or schema
    /// is not valid, where it is encrypted or keeps data in another file, and where a
    /// limit refuses the next step.
    pub fn open(bytes: &'a [u8], limits: Limits) -> Result<Self, ParquetError> {
        let (footer, start) = footer(bytes, limits)?;
        let mut meter = Meter::new(limits);
        let mut decoder = Decoder::new(footer, start);
        let (mut schema, mut groups, mut metadata): (Place<'_>, Place<'_>, Place<'_>) =
            (None, None, None);
        let mut rows = None;
        let mut version = None;
        decoder.structure(&mut meter, |decoder, id, kind, _| {
            match id {
                1 => version = Some(decoder.int32(kind)?),
                3 => rows = Some(decoder.count(kind)?),
                8 => {
                    let offset = decoder.offset();
                    return Err(if kind == Kind::Struct {
                        ParquetError::Encrypted { offset }
                    } else {
                        ParquetError::MalformedMetadata { offset }
                    });
                }
                // The lists are read below, each after what it depends on.
                2 | 4 | 5 => {
                    let place = Some((*decoder, kind));
                    match id {
                        2 => schema = place,
                        4 => groups = place,
                        _ => metadata = place,
                    }
                    return Ok(false);
                }
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        let malformed = ParquetError::MalformedMetadata { offset: start };
        let (Some(schema), Some(groups), Some(rows), Some(_)) = (schema, groups, rows, version)
        else {
            return Err(malformed);
        };
        if !decoder.is_empty() {
            return Err(ParquetError::MalformedMetadata {
                offset: decoder.offset(),
            });
        }
        let (mut place, kind) = schema;
        let schema = Schema::read(&mut place, kind, &mut meter)?;
        let mut file = Self {
            bytes,
            meter,
            schema,
            rows,
            groups: Vec::new(),
            chunks: Vec::new(),
            metadata: Vec::new(),
            arrow_schema: None,
        };
        let (mut place, kind) = groups;
        file.read_groups(&mut place, kind, start)?;
        if file
            .groups
            .iter()
            .try_fold(0_u64, |sum, &rows| sum.checked_add(rows))
            != Some(rows)
        {
            return Err(malformed);
        }
        if let Some((mut place, kind)) = metadata {
            file.read_metadata(&mut place, kind)?;
        }
        Ok(file)
    }

    /// The fields of the schema.
    #[must_use]
    pub fn schema(&self) -> Fields<'_> {
        Fields::roots(&self.schema.nodes)
    }

    /// The number of columns: the fields of the schema that hold values.
    #[must_use]
    pub const fn columns(&self) -> usize {
        self.schema.columns.len()
    }

    /// The rows of all row groups.
    #[must_use]
    pub const fn rows(&self) -> u64 {
        self.rows
    }

    /// The number of row groups.
    #[must_use]
    pub const fn row_groups(&self) -> usize {
        self.groups.len()
    }

    /// The rows of one row group, or `None` where the file has no such group.
    #[must_use]
    pub fn row_group_rows(&self, group: usize) -> Option<u64> {
        self.groups.get(group).copied()
    }

    /// The metadata of the file, as keys with their values, in the order of the file.
    pub fn metadata(
        &self,
    ) -> impl ExactSizeIterator<Item = (&'a str, Option<&'a str>)> + use<'a, '_> {
        self.metadata.iter().copied()
    }

    /// The values of one column of one row group. The column is the position that
    /// [`DataType::Primitive`](crate::DataType::Primitive) states.
    ///
    /// # Errors
    ///
    /// [`ParquetError::NoColumn`] where the file has no such group or column,
    /// [`ParquetError::UnsupportedCompression`] where the pages of the column are
    /// compressed, and [`ParquetError::Limit`] where the work would pass its limit. The
    /// reader reports the refusals of the pages as it reaches them.
    pub fn column(
        &mut self,
        group: usize,
        column: usize,
    ) -> Result<ColumnReader<'a, '_>, ParquetError> {
        let missing = ParquetError::NoColumn { group, column };
        let shape = *self.schema.columns.get(column).ok_or(missing)?;
        let rows = *self.groups.get(group).ok_or(missing)?;
        // The chunks were read group by group, one for each column.
        let chunk = self
            .chunks
            .get(group * self.schema.columns.len() + column)
            .copied()
            .ok_or(missing)?;
        if chunk.codec != 0 {
            return Err(ParquetError::UnsupportedCompression {
                column,
                codec: chunk.codec,
            });
        }
        let end = chunk.start.saturating_add(chunk.length);
        let pages = self.bytes.get(chunk.start..end).unwrap_or_default();
        let node = self.schema.nodes.get(shape.node).ok_or(missing)?;
        let start = Start {
            chunk: pages,
            offset: chunk.start,
            shape: Shape {
                column,
                physical: shape.physical,
                definition: shape.definition,
                repetition: shape.repetition,
            },
            path: Path::new(&self.schema.nodes, shape.node, chunk.start, &mut self.meter)?,
            logical: node.logical(),
            slots: chunk.slots,
            rows,
        };
        Ok(ColumnReader::new(&start, &mut self.meter))
    }

    /// The bytes of the Arrow schema in the metadata, or `None` where the file has none.
    /// They are one message of an Arrow stream.
    ///
    /// # Errors
    ///
    /// [`ParquetError::InvalidArrowSchema`] where the value is not Base64, and
    /// [`ParquetError::Limit`] where the work, the decoded bytes or the memory would pass a
    /// limit.
    pub fn arrow_schema(&mut self) -> Result<Option<Vec<u8>>, ParquetError> {
        let Some(text) = self.arrow_schema else {
            return Ok(None);
        };
        let refused = |error: Base64Error| ParquetError::InvalidArrowSchema {
            offset: error.offset(),
        };
        // The text lies in the input, so its position there is known.
        let offset = text.as_ptr().addr() - self.bytes.as_ptr().addr();
        self.meter.charge(Total::Work, wide(text.len()), offset)?;
        let length = decoded_len(text.as_bytes(), Whitespace::Refuse).map_err(refused)?;
        self.meter.charge(Total::Decoded, wide(length), offset)?;
        let mut decoded = Vec::new();
        self.meter.reserve(&mut decoded, length, offset)?;
        decoded.resize(length, 0);
        decode_to_slice(text.as_bytes(), Whitespace::Refuse, &mut decoded).map_err(refused)?;
        Ok(Some(decoded))
    }

    fn read_groups(
        &mut self,
        decoder: &mut Decoder<'a>,
        kind: Kind,
        footer: usize,
    ) -> Result<(), ParquetError> {
        let count = decoder.list(kind, Kind::Struct, &mut self.meter)?;
        let offset = decoder.offset();
        self.meter.reserve(&mut self.groups, count, offset)?;
        let chunks = count.saturating_mul(self.schema.columns.len());
        self.meter.reserve(&mut self.chunks, chunks, offset)?;
        for _ in 0..count {
            self.read_group(decoder, footer)?;
        }
        Ok(())
    }

    fn read_group(&mut self, decoder: &mut Decoder<'a>, footer: usize) -> Result<(), ParquetError> {
        let offset = decoder.offset();
        let Self {
            meter,
            schema,
            groups,
            chunks,
            ..
        } = self;
        let mut rows = None;
        let mut columns = false;
        decoder.structure(meter, |decoder, id, kind, meter| {
            match id {
                1 => {
                    if decoder.list(kind, Kind::Struct, meter)? != schema.columns.len() {
                        return Err(ParquetError::MalformedMetadata {
                            offset: decoder.offset(),
                        });
                    }
                    for column in &schema.columns {
                        chunks.push(read_chunk(decoder, column.physical, footer, meter)?);
                    }
                    columns = true;
                }
                3 => rows = Some(decoder.count(kind)?),
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        let (Some(rows), true) = (rows, columns) else {
            return Err(ParquetError::MalformedMetadata { offset });
        };
        meter.charge(Total::Rows, rows, offset)?;
        groups.push(rows);
        Ok(())
    }

    fn read_metadata(&mut self, decoder: &mut Decoder<'a>, kind: Kind) -> Result<(), ParquetError> {
        let count = decoder.list(kind, Kind::Struct, &mut self.meter)?;
        self.meter
            .reserve(&mut self.metadata, count, decoder.offset())?;
        for _ in 0..count {
            let offset = decoder.offset();
            let (mut key, mut value) = (None, None);
            decoder.structure(&mut self.meter, |decoder, id, kind, meter| {
                match id {
                    1 => key = Some(decoder.string(kind, meter)?),
                    2 => value = Some(decoder.string(kind, meter)?),
                    _ => return Ok(false),
                }
                Ok(true)
            })?;
            let key = key.ok_or(ParquetError::MalformedMetadata { offset })?;
            self.metadata.push((key, value));
        }
        let entry = self.metadata.iter().find(|(key, _)| *key == ARROW_SCHEMA);
        self.arrow_schema = entry.and_then(|&(_, value)| value);
        Ok(())
    }
}

/// The footer of the file and its position.
fn footer(bytes: &[u8], limits: Limits) -> Result<(&[u8], usize), ParquetError> {
    if bytes.len() > limits.input_bytes {
        return Err(ParquetError::Limit {
            kind: LimitKind::Input,
            limit: wide(limits.input_bytes),
            offset: limits.input_bytes,
        });
    }
    let magic = |offset: usize| match bytes.get(offset..offset + MAGIC.len()) {
        Some(found) if found == MAGIC => Ok(()),
        Some(found) if found == ENCRYPTED => Err(ParquetError::Encrypted { offset }),
        _ => Err(ParquetError::NotParquet { offset }),
    };
    magic(0)?;
    // The magic number at both ends and the length of the footer.
    let end = bytes
        .len()
        .checked_sub(3 * MAGIC.len())
        .ok_or(ParquetError::Truncated {
            offset: bytes.len(),
        })?
        + MAGIC.len();
    magic(end + MAGIC.len())?;
    let length = bytes
        .get(end..)
        .and_then(<[u8]>::first_chunk::<4>)
        .ok_or(ParquetError::Truncated { offset: end })?;
    let start = usize::try_from(u32::from_le_bytes(*length))
        .ok()
        .and_then(|length| end.checked_sub(length))
        .filter(|&start| start >= MAGIC.len())
        .ok_or(ParquetError::Truncated { offset: end })?;
    let footer = bytes
        .get(start..end)
        .ok_or(ParquetError::Truncated { offset: start })?;
    Ok((footer, start))
}

/// The metadata of one column chunk, as far as the reader uses it.
#[derive(Clone, Copy, Debug, Default)]
struct ChunkMetadata {
    physical: Option<i32>,
    codec: Option<i32>,
    slots: Option<u64>,
    length: Option<u64>,
    data: Option<u64>,
    dictionary: Option<u64>,
    index: Option<u64>,
}

fn read_chunk(
    decoder: &mut Decoder<'_>,
    physical: crate::schema::Physical,
    footer: usize,
    meter: &mut Meter,
) -> Result<Chunk, ParquetError> {
    let offset = decoder.offset();
    let malformed = ParquetError::MalformedMetadata { offset };
    let mut metadata = None;
    decoder.structure(meter, |decoder, id, kind, meter| {
        match id {
            1 => {
                return Err(ParquetError::ExternalData { offset });
            }
            3 if kind == Kind::Struct => metadata = Some(read_chunk_metadata(decoder, meter)?),
            8 | 9 => {
                let encrypted = matches!((id, kind), (8, Kind::Struct) | (9, Kind::Binary));
                return Err(if encrypted {
                    ParquetError::Encrypted { offset }
                } else {
                    malformed
                });
            }
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    let metadata: ChunkMetadata = metadata.ok_or(malformed)?;
    let (Some(number), Some(codec), Some(slots), Some(length), Some(data)) = (
        metadata.physical,
        metadata.codec,
        metadata.slots,
        metadata.length,
        metadata.data,
    ) else {
        return Err(malformed);
    };
    // A dictionary or index page can come before the data pages. Some writers state zero
    // for none.
    let first = [metadata.dictionary, metadata.index]
        .into_iter()
        .flatten()
        .filter(|&offset| offset > 0)
        .fold(data, u64::min);
    let start = usize::try_from(first).map_err(|_| malformed)?;
    let length = usize::try_from(length).map_err(|_| malformed)?;
    let inside = start >= MAGIC.len() && start.checked_add(length).is_some_and(|end| end <= footer);
    if number != physical.number() || !(inside || length == 0) {
        return Err(malformed);
    }
    Ok(Chunk {
        start,
        length,
        slots,
        codec,
    })
}

fn read_chunk_metadata(
    decoder: &mut Decoder<'_>,
    meter: &mut Meter,
) -> Result<ChunkMetadata, ParquetError> {
    let mut metadata = ChunkMetadata::default();
    decoder.structure(meter, |decoder, id, kind, _| {
        match id {
            1 => metadata.physical = Some(decoder.int32(kind)?),
            4 => metadata.codec = Some(decoder.int32(kind)?),
            5 => metadata.slots = Some(decoder.count(kind)?),
            7 => metadata.length = Some(decoder.count(kind)?),
            9 => metadata.data = Some(decoder.count(kind)?),
            10 => metadata.index = Some(decoder.count(kind)?),
            11 => metadata.dictionary = Some(decoder.count(kind)?),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok(metadata)
}
