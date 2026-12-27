// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Authenticated encryption with AES-256.
//!
//! This version holds the block cipher alone and has no public operation.

#![forbid(unsafe_code)]
#![no_std]
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the modes that call the cipher are not in this version"
    )
)]

#[cfg(test)]
extern crate std;

mod bitslice;
