// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! CRC-32/ISO-HDLC, the checksum of ISO 3309, gzip, zip and PNG, at once and
//! in a stream.
//!
//! | Operation | Items |
//! |---|---|
//! | checksum of one slice | [`Crc32::checksum`] |
//! | checksum of a message in parts | [`Crc32::new`], [`Crc32::update`], [`Crc32::finalize`] |
//! | run one named path | [`Crc32Backend`] |
//!
//! The polynomial `0x04C11DB7` is processed bit-reflected (`0xEDB88320`), the
//! register starts at `0xFFFFFFFF` and the result is complemented. The check
//! value, the CRC of `"123456789"`, is `0xCBF43926`. The iSCSI and ext4
//! checksum called CRC-32C has another polynomial and is not this one.
//!
//! ```
//! use thin_rust_crc32::Crc32;
//!
//! assert_eq!(Crc32::checksum(b"123456789"), 0xCBF4_3926);
//! let mut crc = Crc32::new();
//! crc.update(b"1234");
//! crc.update(b"56789");
//! assert_eq!(crc.finalize(), 0xCBF4_3926);
//! ```
//!
//! A CRC finds accidental damage. Anyone can make data with a chosen CRC, so
//! it authenticates nothing.
//!
//! No operation can fail, so the crate has no error type. An item that names an
//! execution path answers `None` where that path cannot run.
//!
//! # The `std` feature
//!
//! The crate links `core` only and depends on nothing. The default feature
//! `std` asks the processor which paths it can run. Without it the paths are
//! those the build target enables. The feature adds no item and changes no
//! result. No environment variable is read.
//!
//! # Cost
//!
//! Nothing allocates. The work is one pass over the bytes, and a [`Crc32`]
//! holds a register and its path and buffers nothing. The default path
//! depends on the target and the length of each input.
//!
//! * x86-64 folds 256 bytes at a time with `vpclmulqdq` on AVX-512, or 64 at
//!   a time with `pclmulqdq`, from inputs of 16 bytes on. Shorter inputs
//!   use the portable tables directly.
//! * 64-bit Arm runs the `crc32` instructions, eight bytes in each.
//! * Other targets, WebAssembly included, run the portable path. Sixteen
//!   lookup tables of 1 KiB, computed from the polynomial at compile time,
//!   take sixteen bytes at a time.
//!
//! # Unsafe code
//!
//! The private `kernel` module is the only one that may contain unsafe code.
//! It holds the calls into the functions compiled for a processor feature,
//! each made only once the feature is known to be there. The functions
//! themselves are safe. The portable path is built on every target and
//! contains no unsafe code. A build for WebAssembly, or for any target other
//! than x86-64 and little-endian 64-bit Arm, has none at all.

#![deny(unsafe_code)]
#![no_std]

#[cfg(any(feature = "std", test))]
extern crate std;

mod backend;
mod crc;
#[cfg(target_arch = "x86_64")]
mod fold;
#[cfg_attr(
    any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_endian = "little")
    ),
    expect(
        unsafe_code,
        reason = "the optimal form beside a safe base path: each block carries its proof"
    )
)]
mod kernel;
mod portable;

pub use backend::Crc32Backend;
pub use crc::{Crc32, Crc32Combiner};

/// The generator polynomial with its `x^32` term: bit `d` is the coefficient
/// of `x^d`.
const POLYNOMIAL: u64 = 0x1_04C1_1DB7;

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
