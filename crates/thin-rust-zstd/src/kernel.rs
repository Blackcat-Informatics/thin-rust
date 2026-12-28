// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{ErrorKind, Fallible};

/// Match extension implementation. Each available backend produces identical bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Backend {
    /// Portable Rust on every target.
    Portable,
    /// Compare 32 bytes at a time.
    Avx2,
    /// Compare 64 bytes at a time.
    Avx512,
    /// Arm paired loads over a cache line.
    Arm64,
}
pub(crate) type Prefix = fn(&[u8], &[u8]) -> usize;
#[cfg(target_arch = "x86_64")]
macro_rules! supports {
    ($feature:tt) => {{
        #[cfg(feature = "std")]
        {
            std::is_x86_feature_detected!($feature)
        }
        #[cfg(not(feature = "std"))]
        {
            cfg!(target_feature = $feature)
        }
    }};
}
impl Backend {
    /// Whether this CPU and build can run this implementation.
    #[must_use]
    pub fn is_available(self) -> bool {
        self.prefix().is_ok()
    }
    /// Available implementations in preference order.
    pub fn available() -> impl Iterator<Item = Self> {
        [Self::Avx512, Self::Avx2, Self::Arm64, Self::Portable]
            .into_iter()
            .filter(|left| left.is_available())
    }
    /// Preferred backend for the current host.
    #[must_use]
    pub fn selected() -> Self {
        Self::available().next().unwrap_or(Self::Portable)
    }
    pub(crate) fn prefix(self) -> Fallible<Prefix> {
        match self {
            Self::Portable => Ok(portable),
            #[cfg(target_arch = "x86_64")]
            Self::Avx2 if supports!("avx2") => Ok(|a, b| {
                // SAFETY: This private adapter is returned only after checking AVX2.
                unsafe { avx2(a, b) }
            }),
            #[cfg(target_arch = "x86_64")]
            Self::Avx512 if supports!("avx512bw") => Ok(|a, b| {
                // SAFETY: Only returned on CPUs supporting AVX-512 byte operations.
                unsafe { wide(a, b) }
            }),
            #[cfg(all(
                target_arch = "aarch64",
                target_endian = "little",
                target_feature = "neon"
            ))]
            Self::Arm64 => Ok(arm64),
            _ => Err(ErrorKind::Parameter),
        }
    }
}
#[inline]
fn portable(a: &[u8], b: &[u8]) -> usize {
    let mut i = 0;
    let n = a.len().min(b.len());
    while i + 8 <= n {
        let mut left = [0; 8];
        let mut right = [0; 8];
        left.copy_from_slice(&a[i..i + 8]);
        right.copy_from_slice(&b[i..i + 8]);
        let diff = u64::from_le_bytes(left) ^ u64::from_le_bytes(right);
        if diff != 0 {
            return i + diff.trailing_zeros() as usize / 8;
        }
        i += 8;
    }
    while i < n && a[i] == b[i] {
        i += 1;
    }
    i
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn avx2(a: &[u8], b: &[u8]) -> usize {
    use core::arch::x86_64::{_mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_movemask_epi8};
    let mut i = 0;
    while i + 32 <= a.len().min(b.len()) {
        // SAFETY: Both unaligned loads are bounded by the shorter slice.
        let (left, right) = unsafe {
            (
                _mm256_loadu_si256(a.as_ptr().add(i).cast()),
                _mm256_loadu_si256(b.as_ptr().add(i).cast()),
            )
        };
        let mask = _mm256_movemask_epi8(_mm256_cmpeq_epi8(left, right));
        if mask != -1 {
            return i + mask.trailing_ones() as usize;
        }
        i += 32;
    }
    i + portable(&a[i..], &b[i..])
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512bw")]
fn wide(a: &[u8], b: &[u8]) -> usize {
    use core::arch::x86_64::{_mm512_cmpeq_epi8_mask, _mm512_loadu_si512};
    let mut i = 0;
    while i + 64 <= a.len().min(b.len()) {
        // SAFETY: Both slices contain the full 64-byte range at this offset. Alignment is unrestricted.
        let (left, right) = unsafe {
            (
                _mm512_loadu_si512(a.as_ptr().add(i).cast()),
                _mm512_loadu_si512(b.as_ptr().add(i).cast()),
            )
        };
        let mask = _mm512_cmpeq_epi8_mask(left, right);
        if mask != u64::MAX {
            return i + mask.trailing_ones() as usize;
        }
        i += 64;
    }
    i + portable(&a[i..], &b[i..])
}
#[cfg(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon"
))]
fn arm64(a: &[u8], b: &[u8]) -> usize {
    // The lane reduction lets LLVM compare bytes without a raw load.
    let mut offset = 0;
    for (left, right) in a.as_chunks::<64>().0.iter().zip(b.as_chunks::<64>().0) {
        let mut differences = 0u128;
        for (&first, &second) in left
            .as_chunks::<16>()
            .0
            .iter()
            .zip(right.as_chunks::<16>().0)
        {
            differences |= u128::from_le_bytes(first) ^ u128::from_le_bytes(second);
        }
        if differences != 0 {
            break;
        }
        offset += 64;
    }
    offset + portable(&a[offset..], &b[offset..])
}
