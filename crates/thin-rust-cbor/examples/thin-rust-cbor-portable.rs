// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a map, write its deterministic encoding and observe the refusal of a
//! repeated key.

#![forbid(unsafe_code)]

use thin_rust_cbor::{Error, Event, Kind, Options, Profile, Reader, encode, validate};

fn main() {
    // {_ "b": 1, "a": [2]}, with an indefinite length and unsorted keys.
    let input = b"\xbf\x61b\x18\x01\x61a\x81\x02\xff";
    let Ok(mut reader) = Reader::new(input, Options::default()) else {
        unreachable!("the input is below the limit")
    };
    let mut events = Vec::new();
    while let Ok(Some(event)) = reader.next_event() {
        events.push(event);
    }
    assert_eq!(reader.validity(), Some(Ok(())));
    assert_eq!(events[1..3], [Event::Text("b"), Event::Unsigned(1)]);

    let deterministic = Options {
        profile: Profile::Deterministic,
        ..Options::default()
    };
    let bytes = encode(&events, deterministic);
    assert_eq!(bytes.as_deref(), Ok(&b"\xa2\x61a\x81\x02\x61b\x01"[..]));

    assert_eq!(
        validate(b"\xa2\x01\x02\x18\x01\x03", Options::default()),
        Err(Error {
            kind: Kind::Duplicate,
            offset: 3
        })
    );
}
