// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

/// A typed CBOR record.
#[derive(Debug, PartialEq, Eq, thin_rust_cbor_derive::Encode, thin_rust_cbor_derive::Decode)]
#[cbor(map)]
pub struct Record<'a> {
    /// Value at map label 0.
    #[cbor(0)]
    pub field_0: thin_rust_cbor_typed::Bounded<1, 23>,
    /// Value at map label 1.
    #[cbor(1)]
    pub field_1: &'a str,
}
