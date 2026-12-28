// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The named execution paths.

/// An execution path for the cipher and, in authenticated modes, its hash.
///
/// Every path gives the same results. The enum names those of every target, so
/// that a caller's code compiles everywhere. A key takes a named one with
/// `with_backend`, which refuses a path that this build or processor cannot run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Backend {
    /// Logical operations and integer products, on every target.
    Portable,
    /// AES on x86-64 with `aes` and `ssse3`. Authenticated modes also need `pclmulqdq`.
    X86Aesni,
    /// Vector AES on x86-64. CBC uses `aes`, `ssse3`, `vaes` and either
    /// `avx2` or `avx512f`. It uses single blocks for encryption and short
    /// decryption. Authenticated modes need `avx2`, `pclmulqdq` and
    /// `vpclmulqdq` as well, plus `avx512bw` and `avx512vl` at 512 bits.
    X86Vaes,
    /// The AES and polynomial multiply instructions of little-endian 64-bit Arm:
    /// `aes` and `neon`.
    Aarch64Aes,
}
