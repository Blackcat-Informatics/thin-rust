// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Decode an explicitly labelled map and a unit enumeration.
#![forbid(unsafe_code)]
use thin_rust_cbor_derive::{Decode, Encode};
use thin_rust_cbor_typed::{Options, from_slice, to_slice};
#[derive(Debug, PartialEq, Eq, Encode, Decode)]
#[cbor(index)]
enum State {
    #[cbor(9)]
    Ready,
    #[cbor(3)]
    Busy,
}
#[derive(Debug, PartialEq, Eq, Encode, Decode)]
#[cbor(map)]
struct Record<'a> {
    #[cbor(2)]
    name: &'a str,
    #[cbor(1)]
    state: State,
}
fn main() {
    let mut out = [0; 6];
    let value = Record {
        name: "x",
        state: State::Ready,
    };
    assert_eq!(to_slice(&value, &mut out, Options::default()), Ok(6));
    assert_eq!(out, [0xa2, 1, 9, 2, 0x61, b'x']);
    assert_eq!(from_slice(&out, Options::default()), Ok(value));
    assert!(from_slice::<State>(&[4], Options::default()).is_err());
}
