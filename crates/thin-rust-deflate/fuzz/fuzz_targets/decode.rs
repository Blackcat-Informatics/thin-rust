// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Decodes arbitrary bytes as DEFLATE, zlib and gzip, whole and in chunks, under a limit.
//! `tests/fuzz_check/mod.rs` states what must hold.

#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| fuzz_check::check(data));
