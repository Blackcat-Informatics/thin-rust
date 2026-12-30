// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Zstandard compression, bounded frame decoding and dictionary training.
//! See [RFC 8878](https://www.rfc-editor.org/rfc/rfc8878).
#![deny(unsafe_code)]
#![no_std]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod block;
mod decode;
mod dictionary;
mod entropy;
mod frame;

pub use decode::{Decoder, Progress, Status, decompress, decompress_into};
pub use dictionary::{Dictionary, PreparedDictionary, Trainer};
pub use frame::{DecodeLimits, Frame, FrameHeader, Frames};

use alloc::vec::Vec;
use core::fmt;
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

const BLOCK: usize = 128 * 1024;
type Fallible<T> = Result<T, ErrorKind>;
fn reserve<T>(v: &mut Vec<T>, extra: usize) -> Fallible<()> {
    v.try_reserve_exact(extra)
        .map_err(|_cause| ErrorKind::Storage)
}

/// A refusal at an absolute byte offset in the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    /// Start of the offending field or compressed block, or the end of a short input.
    pub offset: u64,
    /// What failed.
    pub kind: ErrorKind,
}
/// A decoding, configuration or resource failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The stream ends inside a frame or contains no frame.
    Truncated,
    /// Invalid magic number or reserved header bit.
    Header,
    /// Invalid block type or size.
    Block,
    /// Invalid entropy coding table or bitstream.
    Entropy,
    /// A sequence exceeds the available literals or history.
    Sequence,
    /// Checksum differs from the decoded content.
    Checksum,
    /// Frame size differs from its declaration.
    Size,
    /// Dictionary invalid, absent or mismatched.
    Dictionary,
    /// Caller window limit in bytes.
    Window(u64),
    /// Cumulative output limit in bytes.
    Output(u64),
    /// Allocation or address space exhausted.
    Storage,
    /// Unsupported parameter or execution path.
    Parameter,
    /// The stream has ended or must be reset.
    State,
}

impl ErrorKind {
    const fn at(self, offset: u64) -> Error {
        Error { kind: self, offset }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Zstandard {:?} at byte {}", self.kind, self.offset)
    }
}
impl core::error::Error for Error {}
impl StructuredError for ErrorKind {
    thin_rust_error::error_visit! {
    Truncated=>"zstd-truncated"{},Header=>"zstd-header"{},Block=>"zstd-block"{},
    Entropy=>"zstd-entropy"{},Sequence=>"zstd-sequence"{},Checksum=>"zstd-checksum"{},
    Size=>"zstd-size"{},Dictionary=>"zstd-dictionary"{},
    Window(limit)=>"zstd-window"{"limit"=>ByteCount(u128::from(*limit))},
    Output(limit)=>"zstd-output"{"limit"=>ByteCount(u128::from(*limit))},
    Storage=>"zstd-storage"{},Parameter=>"zstd-parameter"{},State=>"zstd-state"{},
    }
}
impl StructuredError for Error {
    fn visit<'a>(&'a self, v: &mut dyn ErrorVisitor<'a>) {
        self.kind.visit(v);
        if !v.is_stopped() {
            v.value(Some("offset"), ErrorValue::ByteCount(self.offset.into()));
        }
    }
}

mod encode;
#[cfg_attr(
    all(target_arch = "x86_64", target_endian = "little"),
    expect(
        unsafe_code,
        reason = "checked CPU dispatch and unaligned vector reads beside a safe path"
    )
)]
mod kernel;
mod pack;
pub use encode::{
    Encoder, EncoderOptions, Profile, SinkError, compress, compress_bound, compress_into,
};
pub use kernel::Backend;
#[cfg(feature = "std")]
mod io;
#[cfg(feature = "std")]
pub use io::{Reader, Writer};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
