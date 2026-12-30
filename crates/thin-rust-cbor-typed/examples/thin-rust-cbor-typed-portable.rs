// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read an unaligned little-endian array and reject a partial element.
#![forbid(unsafe_code)]
use thin_rust_cbor_typed::{Options, TypedArray, from_slice, to_slice};
fn main() -> Result<(), thin_rust_cbor_typed::Error> {
    let input = [0xd8, 69, 0x42, 1, 2];
    let value: TypedArray<'_> = from_slice(&input, Options::default())?;
    assert_eq!(value.bits(0), Some(513));
    let mut out = [0; 5];
    assert_eq!(to_slice(&value, &mut out, Options::default()), Ok(5));
    assert_eq!(input, out);
    assert!(TypedArray::new(69, &[1]).is_err());
    assert!(from_slice::<u8>(&[25, 1, 0], Options::default()).is_err());
    Ok(())
}
