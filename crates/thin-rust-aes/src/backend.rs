// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The named execution paths.

/// An execution path of the cipher and the hash.
///
/// Every path gives the same results. The enum names those of every target, so
/// that a caller's code compiles everywhere. A key takes a named one with
/// `with_backend`, which refuses a path that this build or processor cannot run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Backend {
    /// Logical operations and integer products, on every target.
    Portable,
    /// The AES and carry-less multiply instructions of x86-64 on one block at a
    /// time: `aes`, `pclmulqdq` and `ssse3`.
    X86Aesni,
    /// The same instructions on several blocks at a time: `vaes`, `vpclmulqdq` and
    /// `avx2`, with 512 bits where the processor also has `avx512f`,
    /// `avx512bw` and `avx512vl`.
    X86Vaes,
    /// The AES and polynomial multiply instructions of little-endian 64-bit Arm:
    /// `aes` and `neon`.
    Aarch64Aes,
}
