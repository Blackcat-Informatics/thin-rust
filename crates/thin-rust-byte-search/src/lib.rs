// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Find the first matching byte in a borrowed slice without allocating.

#![forbid(unsafe_code)]
#![no_std]

/// Returns the zero-based offset of the first occurrence of `needle` in `input`.
///
/// Returns `None` if the slice is empty or contains no occurrence.
#[must_use]
#[inline]
pub fn find_byte(input: &[u8], needle: u8) -> Option<usize> {
    input.iter().position(|&byte| byte == needle)
}

/// Returns the zero-based offset of the first occurrence of either needle in `input`.
///
/// The order of the needles has no effect. They may be equal. Returns `None`
/// if the slice is empty or contains neither needle.
#[must_use]
#[inline]
pub fn find_byte2(input: &[u8], first: u8, second: u8) -> Option<usize> {
    input
        .iter()
        .position(|&byte| byte == first || byte == second)
}

/// Returns the zero-based offset of the first member of `members` in `input`.
///
/// `members[usize::from(byte)]` is true exactly for bytes in the class.
/// Returns `None` if the slice is empty or contains no member.
#[must_use]
#[inline]
pub fn find_byte_in(input: &[u8], members: &[bool; 256]) -> Option<usize> {
    input.iter().position(|&byte| members[usize::from(byte)])
}
