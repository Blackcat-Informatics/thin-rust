// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The structure of a MIME message as borrowed events.
//!
//! [`Reader`] walks one complete message under RFC 2045, RFC 2046 and RFC 5322
//! and reports the start and end of each entity, its header fields, its body,
//! and the delimiter lines between parts. Each byte of the message belongs to
//! exactly one event, so joining [`Event::raw`] writes the message back.
//!
//! The caller sets every limit: [`Limits`] holds the sizes, and the length of
//! the storage lent to [`Reader::new`] is the nesting depth.
//!
//! [`ContentType`] and [`transfer_encoding`] read the two field bodies on which
//! the structure depends. Decoding a body, converting a charset and recovering
//! from a refusal are left to the caller. The crate links `core` only and
//! allocates nothing.

#![forbid(unsafe_code)]
#![no_std]

mod error;
mod reader;
mod value;

pub use error::{MimeError, ValueError};
pub use reader::{EntityKind, Event, Field, Limits, Open, Reader};
pub use value::{ContentType, Parameter, Parameters, Value, transfer_encoding};
