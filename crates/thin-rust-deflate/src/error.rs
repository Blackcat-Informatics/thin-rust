// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The one error type every decoder in the crate reports: what was refused and
//! where.

use core::fmt;

use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

/// Which Huffman alphabet a code-construction error is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Alphabet {
    /// The code-length code of a dynamic block header (RFC 1951 §3.2.7).
    CodeLength,
    /// The literal/length alphabet (symbols 0–287).
    LiteralLength,
    /// The distance alphabet (symbols 0–31).
    Distance,
}

impl StructuredError for Alphabet {
    thin_rust_error::error_visit! {
        CodeLength => "deflate-code-length" {},
        LiteralLength => "deflate-literal-length" {},
        Distance => "deflate-distance" {},
    }
}

impl fmt::Display for Alphabet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::CodeLength => "code-length",
            Self::LiteralLength => "literal/length",
            Self::Distance => "distance",
        })
    }
}

/// A refused DEFLATE, zlib or gzip stream: the [kind](Self::kind) of refusal and its
/// [offset](Self::offset) in the input.
///
/// Both are properties of the input bytes and of the caller's limits, never of
/// how the input was split into chunks. A decoder that has returned an error
/// keeps returning it. Making, copying and inspecting an error allocate
/// nothing.
///
/// Structured inspection reports the code and the fields of the kind, then
/// `offset`, a byte count.
///
/// ```
/// use thin_rust_deflate::{ErrorKind, inflate};
///
/// // A final block of the reserved type 11.
/// let refused = inflate::decompress(&[0b111]).map_err(|error| (error.kind(), error.offset()));
/// assert_eq!(refused, Err((ErrorKind::InvalidBlockType, 0)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Error {
    kind: ErrorKind,
    offset: u64,
}

impl Error {
    pub(crate) const fn new(kind: ErrorKind, offset: u64) -> Self {
        Self { kind, offset }
    }

    /// What was refused.
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The offset in the whole input, in bytes, at which decoding stopped.
    ///
    /// * In a DEFLATE stream, the byte that holds the first bit the decoder did
    ///   not accept: the refused field or symbol itself, or what follows it
    ///   where only the whole shows the fault, as with a set of code lengths
    ///   or a distance.
    /// * In a zlib or gzip header or trailer, the first byte of the refused field, also
    ///   where the field is longer than the caller's limit. An extra field
    ///   begins with its length, `XLEN`. For
    ///   [`TrailingGarbage`](ErrorKind::TrailingGarbage), the first byte after
    ///   the last member.
    /// * For [`Truncated`](ErrorKind::Truncated) and
    ///   [`Empty`](ErrorKind::Empty), the length of the input.
    /// * For [`LimitExceeded`](ErrorKind::LimitExceeded), the byte that holds
    ///   the first bit of the first symbol whose output does not fit whole. For
    ///   a match, that is the first bit of its length. In a stored block, the
    ///   first byte that does not fit.
    #[must_use]
    pub const fn offset(&self) -> u64 {
        self.offset
    }
}

/// What a decoder refused.
///
/// The codes of structured inspection begin with `deflate-` for a fault in a
/// DEFLATE stream and with `zlib-` or `gzip-` for a fault in the container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// A block header carries `BTYPE = 11`, which RFC 1951 §3.2.3 reserves.
    InvalidBlockType,
    /// A stored block's `NLEN` is not the one's complement of its `LEN`
    /// (RFC 1951 §3.2.4).
    StoredLengthMismatch {
        /// The `LEN` field.
        len: u16,
        /// The `NLEN` field.
        nlen: u16,
    },
    /// `HLIT` names more than the 286 literal/length codes RFC 1951 §3.2.7
    /// allows.
    TooManyLengthCodes {
        /// The number of literal/length code lengths the header declared.
        count: u16,
    },
    /// Code-length symbol 16 ("copy the previous length") appeared before any
    /// length had been read.
    RepeatWithoutPrevious,
    /// A code-length run extends past the `HLIT + HDIST` lengths the header
    /// declared.
    CodeLengthsOverrun,
    /// The code lengths over-subscribe the code space: no prefix code has them.
    OversubscribedCode {
        /// The alphabet whose lengths are impossible.
        alphabet: Alphabet,
    },
    /// The literal/length code gives the end-of-block symbol (256) no code, so
    /// the block could never end.
    MissingEndOfBlock,
    /// The data reached a bit pattern the block's (incomplete) code does not
    /// assign.
    InvalidCode {
        /// The alphabet the pattern was read in.
        alphabet: Alphabet,
    },
    /// Literal/length symbol 286 or 287 occurred in the data (RFC 1951
    /// §3.2.5: they "will never actually occur").
    InvalidLengthSymbol {
        /// The symbol read.
        symbol: u16,
    },
    /// Distance symbol 30 or 31 occurred in the data.
    InvalidDistanceSymbol {
        /// The symbol read.
        symbol: u16,
    },
    /// A back-reference exceeds the available history.
    DistanceTooFar {
        /// The distance the match names.
        distance: u32,
        /// Bytes available within the declared window.
        available: u64,
    },
    /// The input ended inside a stream, a block, a container header or a trailer.
    Truncated,
    /// Decoding would produce more than the caller's output limit.
    LimitExceeded {
        /// The limit, in decompressed bytes.
        limit: u64,
    },
    /// Bytes follow the end of a raw DEFLATE or zlib stream decoded as a slice.
    TrailingData,
    /// The zlib method, window size or header check is invalid.
    InvalidZlibHeader,
    /// The zlib stream requires a preset dictionary.
    PresetDictionary,
    /// The zlib checksum differs from the checksum of the decoded bytes.
    AdlerMismatch {
        /// Checksum in the trailer.
        stored: u32,
        /// Checksum of the decoded bytes.
        computed: u32,
    },
    /// The input does not begin with the gzip identification bytes `1f 8b`.
    NotGzip,
    /// A gzip member names a compression method other than 8 (deflate).
    UnsupportedMethod {
        /// The `CM` byte.
        method: u8,
    },
    /// A gzip member sets one of the reserved `FLG` bits 5–7, which RFC 1952
    /// §2.3.1.2 requires a decoder to refuse.
    ReservedFlags {
        /// The `FLG` byte.
        flags: u8,
    },
    /// The extra field of a gzip member is longer than the caller's limit.
    ExtraLimitExceeded {
        /// The limit, in bytes after the length field.
        limit: u64,
    },
    /// The name in a gzip header is longer than the caller's limit.
    NameLimitExceeded {
        /// The limit, in bytes before the zero byte.
        limit: u64,
    },
    /// The comment in a gzip header is longer than the caller's limit.
    CommentLimitExceeded {
        /// The limit, in bytes before the zero byte.
        limit: u64,
    },
    /// The 16-bit header checksum (`FHCRC`) does not match the header bytes.
    HeaderCrcMismatch {
        /// The checksum the header carries.
        stored: u16,
        /// The low 16 bits of the CRC-32 of the header bytes.
        computed: u16,
    },
    /// A member's trailer CRC-32 does not match its decompressed bytes.
    CrcMismatch {
        /// The zero-based member index.
        member: u64,
        /// The trailer's CRC-32.
        stored: u32,
        /// The CRC-32 of the bytes decoded.
        computed: u32,
    },
    /// A member's trailer `ISIZE` does not equal its decompressed size modulo
    /// 2^32.
    SizeMismatch {
        /// The zero-based member index.
        member: u64,
        /// The trailer's `ISIZE`.
        stored: u32,
        /// The decoded size modulo 2^32.
        computed: u32,
    },
    /// Bytes after the last complete gzip member do not begin another member.
    TrailingGarbage,
    /// The input held no gzip member at all.
    Empty,
}

impl StructuredError for Error {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        self.kind.visit(visitor);
        if !visitor.is_stopped() {
            visitor.value(
                Some("offset"),
                ErrorValue::ByteCount(u128::from(self.offset)),
            );
        }
    }
}

impl StructuredError for ErrorKind {
    thin_rust_error::error_visit! {
        InvalidBlockType => "deflate-invalid-block-type" {},
        StoredLengthMismatch { len, nlen } => "deflate-stored-length" {
            "len" => Unsigned(u128::from(*len)), "nlen" => Unsigned(u128::from(*nlen)),
        },
        TooManyLengthCodes { count } => "deflate-too-many-length-codes" { "count" => Unsigned(u128::from(*count)) },
        RepeatWithoutPrevious => "deflate-repeat-without-previous" {},
        CodeLengthsOverrun => "deflate-code-lengths-overrun" {},
        OversubscribedCode { alphabet } => "deflate-oversubscribed-code" { "alphabet" => Record(alphabet) },
        MissingEndOfBlock => "deflate-missing-end-of-block" {},
        InvalidCode { alphabet } => "deflate-invalid-code" { "alphabet" => Record(alphabet) },
        InvalidLengthSymbol { symbol } => "deflate-invalid-length-symbol" { "symbol" => Unsigned(u128::from(*symbol)) },
        InvalidDistanceSymbol { symbol } => "deflate-invalid-distance-symbol" { "symbol" => Unsigned(u128::from(*symbol)) },
        DistanceTooFar { distance, available } => "deflate-distance-too-far" {
            "distance" => ByteCount(u128::from(*distance)), "available" => ByteCount(u128::from(*available)),
        },
        Truncated => "deflate-truncated" {},
        LimitExceeded { limit } => "deflate-limit-exceeded" { "limit" => ByteCount(u128::from(*limit)) },
        TrailingData => "deflate-trailing-data" {},
        InvalidZlibHeader => "zlib-invalid-header" {},
        PresetDictionary => "zlib-preset-dictionary" {},
        AdlerMismatch { stored, computed } => "zlib-adler-mismatch" {
            "stored" => Unsigned(u128::from(*stored)), "computed" => Unsigned(u128::from(*computed)),
        },
        NotGzip => "gzip-not-gzip" {},
        UnsupportedMethod { method } => "gzip-unsupported-method" { "method" => Unsigned(u128::from(*method)) },
        ReservedFlags { flags } => "gzip-reserved-flags" { "flags" => Unsigned(u128::from(*flags)) },
        ExtraLimitExceeded { limit } => "gzip-extra-limit-exceeded" { "limit" => ByteCount(u128::from(*limit)) },
        NameLimitExceeded { limit } => "gzip-name-limit-exceeded" { "limit" => ByteCount(u128::from(*limit)) },
        CommentLimitExceeded { limit } => "gzip-comment-limit-exceeded" { "limit" => ByteCount(u128::from(*limit)) },
        HeaderCrcMismatch { stored, computed } => "gzip-header-crc-mismatch" {
            "stored" => Unsigned(u128::from(*stored)), "computed" => Unsigned(u128::from(*computed)),
        },
        CrcMismatch { member, stored, computed } => "gzip-crc-mismatch" {
            "member" => Unsigned(u128::from(*member)), "stored" => Unsigned(u128::from(*stored)), "computed" => Unsigned(u128::from(*computed)),
        },
        SizeMismatch { member, stored, computed } => "gzip-size-mismatch" {
            "member" => Unsigned(u128::from(*member)), "stored" => Unsigned(u128::from(*stored)), "computed" => Unsigned(u128::from(*computed)),
        },
        TrailingGarbage => "gzip-trailing-garbage" {},
        Empty => "gzip-empty" {},
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at input byte {}", self.kind, self.offset)
    }
}

impl fmt::Display for ErrorKind {
    #[expect(clippy::too_many_lines, reason = "one arm for each kind")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBlockType => f.write_str("reserved block type 11"),
            Self::StoredLengthMismatch { len, nlen } => write!(
                f,
                "stored block LEN {len:#06x} and NLEN {nlen:#06x} are not complements"
            ),
            Self::TooManyLengthCodes { count } => {
                write!(
                    f,
                    "{count} literal/length codes declared; at most 286 exist"
                )
            }
            Self::RepeatWithoutPrevious => {
                f.write_str("code-length repeat (16) with no previous length")
            }
            Self::CodeLengthsOverrun => {
                f.write_str("code-length run exceeds the declared number of lengths")
            }
            Self::OversubscribedCode { alphabet } => {
                write!(f, "over-subscribed {alphabet} code lengths")
            }
            Self::MissingEndOfBlock => f.write_str("end-of-block symbol has no code"),
            Self::InvalidCode { alphabet } => write!(f, "unassigned {alphabet} code in data"),
            Self::InvalidLengthSymbol { symbol } => {
                write!(
                    f,
                    "literal/length symbol {symbol} does not occur in valid data"
                )
            }
            Self::InvalidDistanceSymbol { symbol } => {
                write!(f, "distance symbol {symbol} does not occur in valid data")
            }
            Self::DistanceTooFar {
                distance,
                available,
            } => write!(
                f,
                "distance {distance} exceeds the available history of {available} bytes"
            ),
            Self::Truncated => f.write_str("input ended inside the stream"),
            Self::LimitExceeded { limit } => {
                write!(f, "decompressed output exceeds the {limit}-byte limit")
            }
            Self::TrailingData => f.write_str("bytes follow the end of the deflate stream"),
            Self::InvalidZlibHeader => f.write_str("invalid zlib header"),
            Self::PresetDictionary => f.write_str("zlib stream requires a preset dictionary"),
            Self::AdlerMismatch { stored, computed } => write!(
                f,
                "zlib Adler-32 mismatch (stored {stored:#010x}, computed {computed:#010x})"
            ),
            Self::NotGzip => f.write_str("not a gzip member (missing 1f 8b)"),
            Self::UnsupportedMethod { method } => {
                write!(f, "gzip compression method {method} is not deflate (8)")
            }
            Self::ReservedFlags { flags } => {
                write!(f, "gzip FLG {flags:#04x} sets reserved bits")
            }
            Self::ExtraLimitExceeded { limit } => {
                write!(f, "gzip extra field exceeds the {limit}-byte limit")
            }
            Self::NameLimitExceeded { limit } => {
                write!(f, "gzip name exceeds the {limit}-byte limit")
            }
            Self::CommentLimitExceeded { limit } => {
                write!(f, "gzip comment exceeds the {limit}-byte limit")
            }
            Self::HeaderCrcMismatch { stored, computed } => write!(
                f,
                "gzip header CRC16 {stored:#06x} does not match {computed:#06x}"
            ),
            Self::CrcMismatch {
                member,
                stored,
                computed,
            } => write!(
                f,
                "gzip member {member}: CRC-32 {stored:#010x} does not match {computed:#010x}"
            ),
            Self::SizeMismatch {
                member,
                stored,
                computed,
            } => write!(
                f,
                "gzip member {member}: ISIZE {stored} does not match {computed} (mod 2^32)"
            ),
            Self::TrailingGarbage => {
                f.write_str("bytes after the last gzip member do not begin another member")
            }
            Self::Empty => f.write_str("no gzip member in the input"),
        }
    }
}

impl core::error::Error for Error {}

/// Truncation maps to `UnexpectedEof`, everything else to `InvalidData`. The
/// typed error stays reachable through the standard source chain and through
/// structured inspection.
#[cfg(feature = "std")]
impl From<Error> for std::io::Error {
    fn from(error: Error) -> Self {
        let kind = if error.kind == ErrorKind::Truncated {
            std::io::ErrorKind::UnexpectedEof
        } else {
            std::io::ErrorKind::InvalidData
        };
        thin_rust_error::io_error(kind, error)
    }
}
