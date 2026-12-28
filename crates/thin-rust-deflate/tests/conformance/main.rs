// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What the crate reads, writes and refuses, through its public interface.

#![forbid(unsafe_code)]

mod indexed;
mod members;
mod reference;
mod refusals;
mod round_trips;
#[cfg(feature = "std")]
mod stream_io;
mod structured_errors;
mod support;
