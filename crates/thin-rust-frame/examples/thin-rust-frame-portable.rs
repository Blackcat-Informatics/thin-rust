// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Frame a record into storage of a fixed size, and observe the refusal of a
//! field that does not fit.

#![forbid(unsafe_code)]

use thin_rust_frame::{
    Domain, frame_be_labelled_into, frame_le_display_into, frame_le_display_with, frame_le_into,
    frame_le_with, try_frame_le_with,
};

const RECORD: Domain = Domain::new(b"example/v1");

/// A field that the storage has no room for.
#[derive(Debug, PartialEq, Eq)]
struct Full {
    needed: usize,
    available: usize,
}

/// A record of 32 bytes at most.
struct Record {
    bytes: [u8; 32],
    len: usize,
}

impl Record {
    fn append(&mut self, part: &[u8]) -> Result<(), Full> {
        let rest = &mut self.bytes[self.len..];
        let available = rest.len();
        let Some(place) = rest.get_mut(..part.len()) else {
            return Err(Full {
                needed: part.len(),
                available,
            });
        };
        place.copy_from_slice(part);
        self.len += part.len();
        Ok(())
    }
}

/// The preimage of a name and a number as a sum of its bytes, each times its
/// place. It stands for a digest, which is the caller's to choose.
fn toy_digest(name: &str, number: u32) -> Option<u64> {
    let (mut state, mut place) = (0_u64, 0_u64);
    let mut update = |part: &[u8]| {
        for &byte in part {
            place += 1;
            state += place * u64::from(byte);
        }
    };
    frame_le_with(RECORD.as_bytes(), &mut update);
    frame_le_with(name.as_bytes(), &mut update);
    let digits = number.checked_ilog10().unwrap_or(0) as usize + 1;
    frame_le_display_with(digits, &number, &mut update).ok()?;
    Some(state)
}

fn main() {
    assert_eq!(thin_rust_frame::frame_le_len(usize::MAX), None);
    let mut record = Record {
        bytes: [0; 32],
        len: 0,
    };
    assert_eq!(
        try_frame_le_with(RECORD.as_bytes(), |part| record.append(part)),
        Ok(())
    );
    assert_eq!(record.bytes[..record.len], *b"\x0a\0\0\0\0\0\0\0example/v1");
    // The length of the next field fits and its bytes do not.
    assert_eq!(
        try_frame_le_with(&[7; 9], |part| record.append(part)),
        Err(Full {
            needed: 9,
            available: 6
        })
    );

    assert_eq!(toy_digest("ab", 0), toy_digest("ab", 0));
    assert_ne!(toy_digest("ab", 12), toy_digest("ab1", 2));

    let mut field = [0; 18];
    assert_eq!(
        frame_le_display_into(&mut field, &23).as_deref(),
        Ok(b"\x02\0\0\0\0\0\0\x0023".as_slice())
    );
    assert_eq!(
        frame_be_labelled_into(&mut field, "k", b"v").as_deref(),
        Ok(b"\0\0\0\0\0\0\0\x01k\0\0\0\0\0\0\0\x01v".as_slice())
    );
    let before = field;
    assert!(frame_le_into(&mut field, &[1; 11]).is_err());
    assert_eq!(field, before);

    #[cfg(feature = "std")]
    {
        let mut whole = Vec::new();
        thin_rust_frame::frame_le(&mut whole, b"ab");
        thin_rust_frame::frame_be_labelled(&mut whole, "k", b"v");
        assert_eq!(
            whole,
            b"\x02\0\0\0\0\0\0\0ab\0\0\0\0\0\0\0\x01k\0\0\0\0\0\0\0\x01v"
        );
    }
}
