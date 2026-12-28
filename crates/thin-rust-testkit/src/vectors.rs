// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Frozen differential vectors: record an implementation's answers once, then
//! replay them against its replacement forever.
//!
//! A vector file keeps the claim "this implementation answers exactly as that
//! one did" falsifiable after the other one is gone. A recorder test writes the
//! answers of one implementation over a chosen input set, and a permanent test
//! replays the file against another. The file holds answers alone.
//!
//! # The file format
//!
//! A vector file is UTF-8 text in two parts:
//!
//! * **Header** — every line starting with `#`. Free-form comment lines state
//!   where the inputs and answers came from. Lines of the form
//!   `# <key>: <value>` are fields; two are required: `vector-count` (the
//!   number of body lines) and `body-sha256` (the lowercase hex SHA-256 of the
//!   body).
//! * **Body** — every other line, one record per line: tab-separated fields,
//!   each written in the field encoding below. The body the digest covers is
//!   those lines in file order, each terminated by `\n`, so it can be
//!   reproduced with `grep -v '^#' <file> | sha256sum`.
//!
//! Editing any record without regenerating the header fails [`VectorFile::parse`],
//! which is what makes the file tamper-evident: a disagreement between the
//! vectors and the replacement is a defect in the replacement, never a reason
//! to edit a vector.
//!
//! # The field encoding
//!
//! A field is its text, except that `\` is written `\\`, the empty field is
//! written as a lone `\0`, and a byte below `0x21` (space, tab, newline and
//! every other control), `#` and DEL are written `\xHH` with two lowercase
//! hex digits. Everything else — printable ASCII and non-ASCII UTF-8 — is
//! verbatim. [`encode_bytes`] additionally writes every byte of `0x80` and
//! above as `\xHH`, so arbitrary byte strings, valid UTF-8 or not, fit a
//! line. The `#` escape keeps a record from being mistaken for a
//! header line.

use std::borrow::Cow;
use std::fmt::{self, Write as _};

use thin_rust_hex::Digest32;
use thin_rust_sha2::Sha256;

/// The header field naming the number of body records.
pub const COUNT_KEY: &str = "vector-count";
/// The header field carrying the body's SHA-256.
pub const DIGEST_KEY: &str = "body-sha256";
/// The encoding of the empty field.
pub const EMPTY_FIELD: &str = "\\0";

/// Why a vector file or field was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VectorError {
    /// A required header field is absent.
    MissingHeader(&'static str),
    /// A header field appears more than once.
    DuplicateHeader(String),
    /// `vector-count` is not a number.
    MalformedCount(String),
    /// `vector-count` disagrees with the body.
    CountMismatch {
        /// The header's count.
        declared: usize,
        /// The number of body lines.
        actual: usize,
    },
    /// `body-sha256` disagrees with the body.
    DigestMismatch {
        /// The header's digest.
        declared: String,
        /// The digest of the body as it stands.
        actual: String,
    },
    /// A field holds a malformed escape.
    MalformedField {
        /// The encoded field.
        field: String,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// A record handed to the [`Recorder`] has no fields.
    EmptyRecord,
    /// A header key or value cannot be written on one header line.
    MalformedHeader(String),
}

impl fmt::Display for VectorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingHeader(key) => write!(f, "the vector header must declare `{key}`"),
            Self::DuplicateHeader(key) => write!(f, "the vector header declares `{key}` twice"),
            Self::MalformedCount(value) => {
                write!(f, "`{COUNT_KEY}` must be a decimal count, found {value:?}")
            }
            Self::CountMismatch { declared, actual } => write!(
                f,
                "`{COUNT_KEY}` declares {declared} records but the body holds {actual}"
            ),
            Self::DigestMismatch { declared, actual } => write!(
                f,
                "`{DIGEST_KEY}` declares {declared} but the body hashes to {actual}: a record \
                 was edited, or the vectors were regenerated without their header"
            ),
            Self::MalformedField { field, reason } => {
                write!(f, "malformed vector field {field:?}: {reason}")
            }
            Self::EmptyRecord => f.write_str("a vector record needs at least one field"),
            Self::MalformedHeader(text) => {
                write!(f, "header text {text:?} does not fit one header line")
            }
        }
    }
}

impl std::error::Error for VectorError {}

impl thin_rust_error::StructuredError for VectorError {
    thin_rust_error::error_visit! {
        MissingHeader(key) => "vector-missing-header" { "key" => Code(key) },
        DuplicateHeader(key) => "vector-duplicate-header" { "key" => Text(key) },
        MalformedCount(value) => "vector-malformed-count" { "value" => Text(value) },
        CountMismatch { declared, actual } => "vector-count-mismatch" {
            "declared" => Unsigned(*declared as u128),
            "actual" => Unsigned(*actual as u128),
        },
        DigestMismatch { declared, actual } => "vector-digest-mismatch" {
            "declared" => Text(declared),
            "actual" => Text(actual),
        },
        MalformedField { field, reason } => "vector-malformed-field" {
            "field" => Text(field),
            "reason" => Message(reason),
        },
        EmptyRecord => "vector-empty-record" {},
        MalformedHeader(text) => "vector-malformed-header" { "text" => Text(text) },
    }
}

/// One body record: its 1-based line number and its encoded fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record<'a> {
    /// The 1-based line number in the file.
    pub line: usize,
    /// The record's fields, still encoded.
    pub fields: Vec<&'a str>,
}

/// A record borrowed from [`VerifiedVectors`]. Fields stay encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordRef<'a> {
    /// The 1-based line number in the file, counting headers and comments.
    pub line: usize,
    text: &'a str,
}

impl<'a> RecordRef<'a> {
    /// Splits the encoded fields on demand, in file order.
    #[must_use]
    pub fn fields(&self) -> std::str::Split<'a, char> {
        self.text.split('\t')
    }

    /// Split into caller storage and return the populated prefix without
    /// allocating. The fields borrow the file and retain their encoding.
    ///
    /// # Errors
    /// If the row is wider than the buffer, return its field count and
    /// physical line number. The buffer then holds the fields that fit.
    pub fn fields_into<'buf>(
        &self,
        buffer: &'buf mut [&'a str],
    ) -> Result<&'buf [&'a str], FieldCount> {
        let mut fields = self.fields();
        for (index, slot) in buffer.iter_mut().enumerate() {
            let Some(field) = fields.next() else {
                return Ok(&buffer[..index]);
            };
            *slot = field;
        }
        let extra = fields.count();
        if extra == 0 {
            Ok(buffer)
        } else {
            Err(FieldCount {
                line: self.line,
                actual: buffer.len() + extra,
                expected: buffer.len(),
            })
        }
    }

    /// Return a fixed-width record by value, borrowing the encoded fields.
    ///
    /// # Errors
    /// Returns the physical line number and both counts unless exactly
    /// `N` fields are present.
    pub fn fields_array<const N: usize>(&self) -> Result<[&'a str; N], FieldCount> {
        let mut fields = [""; N];
        let actual = self.fields_into(&mut fields)?.len();
        if actual != N {
            return Err(FieldCount {
                line: self.line,
                actual,
                expected: N,
            });
        }
        Ok(fields)
    }
}

/// A row whose width is incompatible with a field destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldCount {
    /// Physical line in the file, starting at one.
    pub line: usize,
    /// Width of the destination.
    pub expected: usize,
    /// Number of fields present.
    pub actual: usize,
}

impl fmt::Display for FieldCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {} has {} fields for {} slots",
            self.line, self.actual, self.expected
        )
    }
}

impl std::error::Error for FieldCount {}

/// A vector file whose headers, record count and body digest have been
/// checked. Only the header index takes heap space. Each pass through
/// [`Self::records`] reads the original text again. As with [`VectorFile`],
/// [`decode_str`] and [`decode_bytes`] check individual field encodings.
#[derive(Debug, Clone)]
pub struct VerifiedVectors<'a> {
    headers: Vec<(&'a str, &'a str)>,
    count: usize,
    text: &'a str,
}

impl<'a> VerifiedVectors<'a> {
    /// Parse `text` and verify its `vector-count` and `body-sha256` against
    /// its body.
    ///
    /// # Errors
    ///
    /// A duplicate header, a missing required header, a malformed count or
    /// a count or digest that disagrees with the body.
    pub fn parse(text: &'a str) -> Result<Self, VectorError> {
        let mut headers: Vec<(&'a str, &'a str)> = Vec::new();
        let mut count = 0;
        let mut body = Sha256::new();
        for line in text.lines() {
            if let Some(comment) = line.strip_prefix('#') {
                if let Some((key, value)) = comment
                    .strip_prefix(' ')
                    .and_then(|field| field.split_once(": "))
                    .filter(|(key, _)| is_header_key(key))
                {
                    if headers.iter().any(|(seen, _)| *seen == key) {
                        return Err(VectorError::DuplicateHeader(key.to_owned()));
                    }
                    headers.push((key, value));
                }
                continue;
            }
            body.update(line.as_bytes());
            body.update(b"\n");
            count += 1;
        }
        let file = Self {
            headers,
            count,
            text,
        };
        let declared_count = file
            .header(COUNT_KEY)
            .ok_or(VectorError::MissingHeader(COUNT_KEY))?;
        let declared_count: usize = declared_count
            .parse()
            .map_err(|_error| VectorError::MalformedCount(declared_count.to_owned()))?;
        if declared_count != count {
            return Err(VectorError::CountMismatch {
                declared: declared_count,
                actual: count,
            });
        }
        let declared_digest = file
            .header(DIGEST_KEY)
            .ok_or(VectorError::MissingHeader(DIGEST_KEY))?;
        let actual_digest = Digest32::new(body.finalize());
        if Digest32::from_hex(declared_digest) != Some(actual_digest) {
            return Err(VectorError::DigestMismatch {
                declared: declared_digest.to_owned(),
                actual: actual_digest.to_hex(),
            });
        }
        Ok(file)
    }

    /// The value of the header field `key`.
    #[must_use]
    pub fn header(&self, key: &str) -> Option<&'a str> {
        find_header(&self.headers, key)
    }

    /// The verified number of body records.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.count
    }

    /// Whether the body contains no records.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Yields borrowed records in file order without allocating.
    pub fn records(&self) -> impl Iterator<Item = RecordRef<'a>> + use<'a> {
        self.text.lines().enumerate().filter_map(|(index, text)| {
            (!text.starts_with('#')).then_some(RecordRef {
                line: index + 1,
                text,
            })
        })
    }

    /// Replay verified rows in order with a fixed number of output fields.
    /// Each complete row supplies its first `inputs` fields and the cleared
    /// `outputs` to `answer`. Append encoded answers to those strings. The
    /// same field table and output capacities serve the whole pass.
    ///
    /// # Errors
    /// Reports the first disagreement and total mismatch count, including
    /// rows shorter than `inputs`, which skip the callback.
    ///
    /// # Panics
    /// Propagates a panic from `answer`.
    pub fn replay_into(
        &self,
        inputs: usize,
        outputs: &mut [String],
        mut answer: impl FnMut(&[&str], &mut [String]),
    ) -> Result<usize, ReplayMismatch> {
        let mut replay = Replay::default();
        let mut fields = Vec::new();
        for record in self.records() {
            fields.clear();
            fields.extend(record.fields());
            replay.check(record.line, &fields, inputs, |given| {
                for field in &mut *outputs {
                    field.clear();
                }
                answer(given, outputs);
                Cow::Borrowed(&*outputs)
            });
        }
        replay.finish(self.len())
    }

    /// Builds a random-access index for lookup and replay without checking
    /// the digest again. The index borrows the encoded fields from the file
    /// and keeps them together in one table.
    ///
    /// # Panics
    ///
    /// If either index table would exceed [`isize::MAX`] bytes.
    #[must_use]
    pub fn into_compact(self) -> CompactVectors<'a> {
        // Count only body separators. Header comments may also contain tabs.
        let field_count = self
            .records()
            .map(|record| 1 + record.text.bytes().filter(|&byte| byte == b'\t').count())
            .sum();
        let mut fields = Vec::with_capacity(field_count);
        let mut rows = Vec::with_capacity(self.len());
        for record in self.records() {
            rows.push(Row {
                line: record.line,
                start: fields.len(),
            });
            fields.extend(record.fields());
        }
        CompactVectors {
            headers: self.headers,
            fields,
            rows,
        }
    }

    /// Indexes the records for repeated access and replay, reusing the
    /// verified headers and digest check.
    #[must_use]
    pub fn into_indexed(self) -> VectorFile<'a> {
        let mut records = Vec::with_capacity(self.len());
        records.extend(self.records().map(|record| Record {
            line: record.line,
            fields: record.fields().collect(),
        }));
        VectorFile {
            headers: self.headers,
            records,
        }
    }
}

fn find_header<'a>(headers: &[(&str, &'a str)], key: &str) -> Option<&'a str> {
    headers
        .iter()
        .find_map(|(seen, value)| (*seen == key).then_some(*value))
}

/// A record in a [`CompactVectors`] index. The slice borrows the index,
/// and each field borrows the original file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexedRecord<'index, 'text> {
    /// The 1-based line number in the file, counting headers and comments.
    pub line: usize,
    /// The record's fields in order, still encoded.
    pub fields: &'index [&'text str],
}

#[derive(Debug, Clone, Copy)]
struct Row {
    line: usize,
    start: usize,
}

/// A verified file with constant-time row and field lookup. Build it with
/// [`VerifiedVectors::into_compact`]. As with [`VectorFile`], use [`decode_str`]
/// or [`decode_bytes`] to check the encoding of a field.
#[derive(Debug, Clone)]
pub struct CompactVectors<'a> {
    headers: Vec<(&'a str, &'a str)>,
    rows: Vec<Row>,
    fields: Vec<&'a str>,
}

impl<'a> CompactVectors<'a> {
    /// The value of the header field `key`.
    #[must_use]
    pub fn header(&self, key: &str) -> Option<&'a str> {
        find_header(&self.headers, key)
    }

    /// The number of body records.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the body contains no records.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The record at zero-based body position `index`, or [`None`] past the end.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<IndexedRecord<'_, 'a>> {
        (index < self.len()).then(|| self.row(index))
    }

    /// Yields records in file order without allocating or scanning the text.
    pub fn records(
        &self,
    ) -> impl ExactSizeIterator<Item = IndexedRecord<'_, 'a>> + DoubleEndedIterator {
        (0..self.len()).map(|index| self.row(index))
    }

    fn row(&self, index: usize) -> IndexedRecord<'_, 'a> {
        let row = self.rows[index];
        let end = self
            .rows
            .get(index + 1)
            .map_or(self.fields.len(), |next| next.start);
        IndexedRecord {
            line: row.line,
            fields: &self.fields[row.start..end],
        }
    }

    /// Replays encoded fields as in [`VectorFile::replay`], passing the first
    /// `inputs` fields of each complete record to `answer`. Returns the
    /// number of records on success.
    ///
    /// # Errors
    ///
    /// Reports the first disagreement and the total number of mismatches.
    /// A record shorter than `inputs` counts as a mismatch and skips `answer`.
    ///
    /// # Panics
    ///
    /// Propagates a panic from `answer`.
    pub fn replay<F>(&self, inputs: usize, answer: F) -> Result<usize, ReplayMismatch>
    where
        F: FnMut(&[&str]) -> Vec<String>,
    {
        replay_records(self.records(), inputs, answer)
    }
}

/// A parsed, digest-verified vector file.
#[derive(Debug, Clone)]
pub struct VectorFile<'a> {
    headers: Vec<(&'a str, &'a str)>,
    records: Vec<Record<'a>>,
}

impl<'a> VectorFile<'a> {
    /// [`Self::parse`] a vector file a test embeds, panicking with the reason when
    /// it does not verify: a tampered or stale fixture is a broken test.
    ///
    /// # Panics
    ///
    /// When [`Self::parse`] refuses `text`.
    #[must_use]
    pub fn load(text: &'a str) -> Self {
        Self::parse(text).unwrap_or_else(|error| panic!("{error}"))
    }

    /// Checks the file with [`VerifiedVectors::parse`] and indexes every
    /// record and its encoded fields.
    ///
    /// # Errors
    ///
    /// The header, count and digest errors of [`VerifiedVectors::parse`].
    pub fn parse(text: &'a str) -> Result<Self, VectorError> {
        VerifiedVectors::parse(text).map(VerifiedVectors::into_indexed)
    }

    /// The value of the header field `key`.
    #[must_use]
    pub fn header(&self, key: &str) -> Option<&'a str> {
        find_header(&self.headers, key)
    }

    /// The body records, in file order.
    #[must_use]
    pub fn records(&self) -> &[Record<'a>] {
        &self.records
    }

    /// Replay every record: the first `inputs` fields go to `answer`, whose
    /// returned fields must equal the record's remaining fields exactly.
    ///
    /// Returns the number of records replayed, or a [`ReplayMismatch`] naming
    /// the first record that differed and counting the rest. Both sides are
    /// compared encoded, so `answer` encodes what it computes with
    /// [`encode_str`] or [`encode_bytes`].
    ///
    /// # Errors
    ///
    /// The first record that differs, with the count of all that do.
    /// A record shorter than `inputs` counts as a mismatch and skips `answer`.
    ///
    /// # Panics
    ///
    /// Propagates a panic from `answer`.
    pub fn replay<F>(&self, inputs: usize, answer: F) -> Result<usize, ReplayMismatch>
    where
        F: FnMut(&[&str]) -> Vec<String>,
    {
        let records = self.records.iter().map(|record| IndexedRecord {
            line: record.line,
            fields: &record.fields,
        });
        replay_records(records, inputs, answer)
    }
}

fn replay_records<'index, 'text: 'index>(
    records: impl ExactSizeIterator<Item = IndexedRecord<'index, 'text>>,
    inputs: usize,
    mut answer: impl FnMut(&[&str]) -> Vec<String>,
) -> Result<usize, ReplayMismatch> {
    let count = records.len();
    let mut replay = Replay::default();
    for record in records {
        replay.check(record.line, record.fields, inputs, |given| {
            Cow::Owned(answer(given))
        });
    }
    replay.finish(count)
}

#[derive(Default)]
struct Replay {
    first: Option<FirstMismatch>,
    mismatches: usize,
}

impl Replay {
    fn check<'out>(
        &mut self,
        line: usize,
        fields: &[&str],
        inputs: usize,
        answer: impl FnOnce(&[&str]) -> Cow<'out, [String]>,
    ) {
        if fields.len() < inputs {
            self.mismatches += 1;
            self.first.get_or_insert_with(|| FirstMismatch {
                line,
                inputs: fields.iter().map(|&field| field.to_owned()).collect(),
                expected: Vec::new(),
                actual: vec![format!(
                    "<the record has {} fields, fewer than the {inputs} inputs>",
                    fields.len()
                )],
            });
            return;
        }
        let (given, expected) = fields.split_at(inputs);
        let actual = answer(given);
        if actual
            .iter()
            .map(String::as_str)
            .ne(expected.iter().copied())
        {
            self.mismatches += 1;
            self.first.get_or_insert_with(|| FirstMismatch {
                line,
                inputs: given.iter().map(|&field| field.to_owned()).collect(),
                expected: expected.iter().map(|&field| field.to_owned()).collect(),
                actual: actual.into_owned(),
            });
        }
    }

    fn finish(self, count: usize) -> Result<usize, ReplayMismatch> {
        match self.first {
            None => Ok(count),
            Some(first) => Err(ReplayMismatch {
                first,
                mismatches: self.mismatches,
                records: count,
            }),
        }
    }
}

/// The first record a replay disagreed with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FirstMismatch {
    line: usize,
    inputs: Vec<String>,
    expected: Vec<String>,
    actual: Vec<String>,
}

/// A replay that disagreed with at least one record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayMismatch {
    first: FirstMismatch,
    mismatches: usize,
    records: usize,
}

impl ReplayMismatch {
    /// The 1-based line of the first differing record.
    #[must_use]
    pub fn first_line(&self) -> usize {
        self.first.line
    }

    /// How many records differed.
    #[must_use]
    pub fn mismatches(&self) -> usize {
        self.mismatches
    }
}

impl fmt::Display for ReplayMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} of {} frozen vectors disagree; the first is shown.\n  \
             line {}: inputs {:?}\n      frozen answer:  {:?}\n      replayed answer: {:?}\n\
             A disagreement is a defect in the implementation under test. \
             Do not edit the vectors to match it.",
            self.mismatches,
            self.records,
            self.first.line,
            self.first.inputs,
            self.first.expected,
            self.first.actual,
        )
    }
}

impl std::error::Error for ReplayMismatch {}

/// Builds a vector file: comment lines, extra header fields, and records.
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    comments: Vec<String>,
    headers: Vec<(String, String)>,
    body: String,
    count: usize,
}

impl Recorder {
    /// An empty recorder, usable in `const` context.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            comments: Vec::new(),
            headers: Vec::new(),
            body: String::new(),
            count: 0,
        }
    }

    /// Append a free-form header comment line (without its leading `# `).
    ///
    /// # Errors
    ///
    /// [`VectorError::MalformedHeader`] for a line break.
    pub fn comment(&mut self, line: &str) -> Result<&mut Self, VectorError> {
        if line.contains(['\n', '\r']) {
            return Err(VectorError::MalformedHeader(line.to_owned()));
        }
        self.comments.push(line.to_owned());
        Ok(self)
    }

    /// Append a `# <key>: <value>` header field. `vector-count` and
    /// `body-sha256` are written by [`Recorder::render`] and refused here.
    ///
    /// # Errors
    ///
    /// [`VectorError::MalformedHeader`] for a reserved or malformed key or a
    /// line break in the value, and [`VectorError::DuplicateHeader`].
    pub fn header(&mut self, key: &str, value: &str) -> Result<&mut Self, VectorError> {
        if !is_header_key(key) || key == COUNT_KEY || key == DIGEST_KEY {
            return Err(VectorError::MalformedHeader(key.to_owned()));
        }
        if value.contains(['\n', '\r']) {
            return Err(VectorError::MalformedHeader(value.to_owned()));
        }
        if self.headers.iter().any(|(seen, _)| seen == key) {
            return Err(VectorError::DuplicateHeader(key.to_owned()));
        }
        self.headers.push((key.to_owned(), value.to_owned()));
        Ok(self)
    }

    /// Append one record of already-encoded fields.
    ///
    /// # Errors
    ///
    /// [`VectorError::EmptyRecord`] for no fields, and
    /// [`VectorError::MalformedField`] for a field in neither encoding.
    pub fn record<S: AsRef<str>>(&mut self, fields: &[S]) -> Result<&mut Self, VectorError> {
        if fields.is_empty() {
            return Err(VectorError::EmptyRecord);
        }
        for field in fields {
            let field = field.as_ref();
            parse_field(field, Encoding::Text, |_| {})
                .or_else(|_text_reason| parse_field(field, Encoding::Bytes, |_| {}))
                .map_err(|reason| VectorError::MalformedField {
                    field: field.to_owned(),
                    reason,
                })?;
        }
        for (index, field) in fields.iter().enumerate() {
            if index > 0 {
                self.body.push('\t');
            }
            self.body.push_str(field.as_ref());
        }
        self.body.push('\n');
        self.count += 1;
        Ok(self)
    }

    /// The finished file: comments, the extra headers, `vector-count`,
    /// `body-sha256`, then the body.
    #[must_use]
    pub fn render(&self) -> String {
        let mut text = String::new();
        self.render_into(&mut text);
        text
    }

    /// Appends the complete file to `text`, reusing spare capacity.
    ///
    /// # Panics
    ///
    /// If the resulting string exceeds [`isize::MAX`] bytes.
    pub fn render_into(&self, text: &mut String) {
        // Each field contributes "# ", ": " and a newline in addition to
        // its key and value. Zero has one decimal digit.
        let comments: usize = self
            .comments
            .iter()
            .map(|line| if line.is_empty() { 2 } else { line.len() + 3 })
            .sum();
        let headers: usize = self
            .headers
            .iter()
            .map(|(key, value)| key.len() + value.len() + 5)
            .sum();
        let digits = self.count.checked_ilog10().unwrap_or(0) as usize + 1;
        let required = COUNT_KEY.len() + digits + DIGEST_KEY.len() + 64 + 10;
        text.reserve(comments + headers + required + self.body.len());
        for comment in &self.comments {
            if comment.is_empty() {
                text.push_str("#\n");
            } else {
                let _ = writeln!(text, "# {comment}");
            }
        }
        for (key, value) in &self.headers {
            let _ = writeln!(text, "# {key}: {value}");
        }
        let _ = writeln!(text, "# {COUNT_KEY}: {}", self.count);
        let digest = Digest32::new(Sha256::digest(self.body.as_bytes()));
        let _ = writeln!(text, "# {DIGEST_KEY}: {digest}");
        text.push_str(&self.body);
    }
}

/// A header key is a non-empty run of lowercase ASCII letters, digits and `-`.
fn is_header_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Whether `byte` is written as `\xHH` in a text field.
const fn escaped_in_text(byte: u8) -> bool {
    byte < 0x21 || byte == b'#' || byte == 0x7f
}

/// Encode a text field.
#[must_use]
pub fn encode_str(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    encode_str_into(text, &mut encoded);
    encoded
}

/// Append one [`encode_str`] field to `encoded`, reusing its storage.
///
/// # Panics
/// If the result would exceed [`isize::MAX`] bytes.
pub fn encode_str_into(text: &str, encoded: &mut String) {
    if text.is_empty() {
        encoded.push_str(EMPTY_FIELD);
        return;
    }
    for character in text.chars() {
        match character {
            '\\' => encoded.push_str("\\\\"),
            ascii if ascii.is_ascii() && escaped_in_text(ascii as u8) => {
                encoded.push_str("\\x");
                thin_rust_hex::encode_into(&[ascii as u8], encoded);
            }
            other => encoded.push(other),
        }
    }
}

/// Encode a byte-string field: [`encode_str`]'s rules, with every byte of
/// `0x80` and above also written `\xHH`.
#[must_use]
pub fn encode_bytes(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len());
    encode_bytes_into(bytes, &mut encoded);
    encoded
}

/// Append one [`encode_bytes`] field to `encoded`, reusing its storage.
///
/// # Panics
/// If the result would exceed [`isize::MAX`] bytes.
pub fn encode_bytes_into(bytes: &[u8], encoded: &mut String) {
    if bytes.is_empty() {
        encoded.push_str(EMPTY_FIELD);
        return;
    }
    for &byte in bytes {
        match byte {
            b'\\' => encoded.push_str("\\\\"),
            byte if escaped_in_text(byte) || byte >= 0x80 => {
                encoded.push_str("\\x");
                thin_rust_hex::encode_into(&[byte], encoded);
            }
            byte => encoded.push(char::from(byte)),
        }
    }
}

/// Decode a byte-string field.
///
/// # Errors
///
/// [`VectorError::MalformedField`] for text that [`encode_bytes`] does not
/// write.
pub fn decode_bytes(field: &str) -> Result<Vec<u8>, VectorError> {
    let mut bytes = Vec::new();
    decode(field, Encoding::Bytes, &mut bytes)?;
    Ok(bytes)
}

/// Decode a text field. A `\xHH` escape above `0x7f` is refused: text fields
/// write non-ASCII verbatim.
///
/// # Errors
///
/// [`VectorError::MalformedField`] for text that [`encode_str`] does not
/// write.
pub fn decode_str(field: &str) -> Result<String, VectorError> {
    let mut bytes = Vec::new();
    decode(field, Encoding::Text, &mut bytes)?;
    String::from_utf8(bytes).map_err(|_error| malformed_utf8(field))
}

fn malformed_utf8(field: &str) -> VectorError {
    VectorError::MalformedField {
        field: field.to_owned(),
        reason: "the decoded field is not UTF-8",
    }
}

/// Decode a byte field into reusable scratch. An unescaped field borrows
/// its bytes directly from the source. Scratch is empty on an error.
///
/// # Errors
/// The same malformed fields as [`decode_bytes`].
pub fn decode_bytes_into<'a>(
    field: &'a str,
    scratch: &'a mut Vec<u8>,
) -> Result<&'a [u8], VectorError> {
    decode_or_borrow(field, Encoding::Bytes, scratch)
}

/// Decode a text field into reusable scratch. An unescaped field borrows
/// its text directly from the source. Scratch is empty on an error.
///
/// # Errors
/// The same malformed fields as [`decode_str`].
pub fn decode_str_into<'a>(
    field: &'a str,
    scratch: &'a mut Vec<u8>,
) -> Result<&'a str, VectorError> {
    str::from_utf8(decode_or_borrow(field, Encoding::Text, scratch)?)
        .map_err(|_error| malformed_utf8(field))
}

/// Which of the two field encodings a field is decoded under.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    /// [`encode_str`]: non-ASCII verbatim.
    Text,
    /// [`encode_bytes`]: every byte of `0x80` and above escaped.
    Bytes,
}

fn decode_or_borrow<'a>(
    field: &'a str,
    encoding: Encoding,
    scratch: &'a mut Vec<u8>,
) -> Result<&'a [u8], VectorError> {
    if field.contains('\\') {
        decode(field, encoding, scratch)?;
        Ok(scratch)
    } else {
        scratch.clear();
        parse_field(field, encoding, |_| {}).map_err(|reason| VectorError::MalformedField {
            field: field.to_owned(),
            reason,
        })?;
        Ok(field.as_bytes())
    }
}

fn decode(field: &str, encoding: Encoding, scratch: &mut Vec<u8>) -> Result<(), VectorError> {
    scratch.clear();
    if field != EMPTY_FIELD {
        scratch.reserve(field.len());
    }
    parse_field(field, encoding, |byte| scratch.push(byte)).map_err(|reason| {
        scratch.clear();
        VectorError::MalformedField {
            field: field.to_owned(),
            reason,
        }
    })
}

/// Each encoding allows just one spelling per value. The recorder checks
/// both encodings without collecting bytes or owning a rejected spelling.
fn parse_field(
    field: &str,
    encoding: Encoding,
    mut emit: impl FnMut(u8),
) -> Result<(), &'static str> {
    if field == EMPTY_FIELD {
        return Ok(());
    }
    if field.is_empty() {
        return Err("the empty field is written `\\0`");
    }
    let bytes = field.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte != b'\\' {
            if escaped_in_text(byte) {
                return Err("a space, control, `#` or DEL byte must be `\\xHH`");
            }
            if byte >= 0x80 && encoding == Encoding::Bytes {
                return Err("a byte-string field writes non-ASCII as `\\xHH`");
            }
            emit(byte);
            index += 1;
            continue;
        }
        match bytes.get(index + 1) {
            Some(b'\\') => {
                emit(b'\\');
                index += 2;
            }
            Some(b'x') => {
                let digits = bytes
                    .get(index + 2..index + 4)
                    .ok_or("`\\x` needs two hex digits")?;
                let high = thin_rust_hex::nibble_canonical(digits[0])
                    .ok_or("`\\x` needs lowercase hex digits")?;
                let low = thin_rust_hex::nibble_canonical(digits[1])
                    .ok_or("`\\x` needs lowercase hex digits")?;
                let value = (high << 4) | low;
                if value >= 0x80 && encoding == Encoding::Text {
                    return Err("a text field writes non-ASCII verbatim, not `\\xHH`");
                }
                if value < 0x80 && !escaped_in_text(value) {
                    return Err("`\\xHH` spells a byte the encoding writes verbatim");
                }
                emit(value);
                index += 4;
            }
            Some(b'0') => return Err("`\\0` is only valid as the whole field"),
            _ => return Err("unknown escape"),
        }
    }
    Ok(())
}

/// The lowercase hex SHA-256 of `data`.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    thin_rust_hex::encode(&Sha256::digest(data))
}

/// The lowercase hex SHA-256 of `answers`, each followed by `\n`: one record's
/// summary of an input set too large to list line by line, such as every
/// Unicode scalar value.
///
/// A replay regenerates the same inputs in the same order, computes its own
/// answers and compares this one field, so a disagreement anywhere in the set
/// fails the record. Each answer should already be in the record's field
/// encoding (see [`encode_str`]), so an answer holding `\n` cannot run into the
/// next one.
///
/// ```
/// use thin_rust_testkit::vectors::{answer_digest, sha256_hex};
///
/// assert_eq!(answer_digest(["a", "b"]), sha256_hex(b"a\nb\n"));
/// ```
pub fn answer_digest<I, S>(answers: I) -> String
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut hasher = Sha256::new();
    for answer in answers {
        hasher.update(answer.as_ref().as_bytes());
        hasher.update(b"\n");
    }
    thin_rust_hex::encode(&hasher.finalize())
}
