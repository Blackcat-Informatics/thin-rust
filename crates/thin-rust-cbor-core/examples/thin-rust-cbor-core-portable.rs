// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check caller-provided storage at its exact boundary.
#![forbid(unsafe_code)]
use thin_rust_cbor_core::{Event, Fixed, Kind, Options, Reader, Writer};
fn main() -> Result<(), thin_rust_cbor_core::Error> {
    type Storage = Fixed<1, 2, 0>;
    let mut bytes = [0; 3];
    let mut writer = Writer::<Storage>::new(&mut bytes, Options::default());
    writer.event(&Event::BeginArray(Some(2)))?;
    writer.write_unsigned(&[1, 2])?;
    writer.event(&Event::End)?;
    assert_eq!(writer.finish_len(), Ok(3));
    assert_eq!(
        Reader::<Storage>::new(&bytes, Options::default())?.finish(),
        Ok(())
    );
    let deep = Reader::<Storage>::new(&[0x81, 0x80], Options::default())?;
    assert!(matches!(deep.finish(),Err(e) if e.kind==Kind::Workspace));
    let mut short = Writer::<Storage>::new(&mut bytes[..1], Options::default());
    assert_eq!(
        short.event(&Event::Unsigned(24)),
        Err(thin_rust_cbor_core::Error {
            kind: Kind::Output,
            offset: 1
        })
    );
    let mut sequence = thin_rust_cbor_core::Sequence::<Fixed<1, 1, 2>>::new(Options::default());
    sequence
        .feed(&[24], |_, _| unreachable!())
        .map_err(|error| thin_rust_cbor_core::Error {
            kind: error.kind,
            offset: 0,
        })?;
    let mut seen = 0;
    sequence
        .feed(&[24, 0], |_, _| seen += 1)
        .map_err(|error| thin_rust_cbor_core::Error {
            kind: error.kind,
            offset: 1,
        })?;
    assert_eq!(seen, 2);
    Ok(())
}
