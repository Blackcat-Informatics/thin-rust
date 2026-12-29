// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Turn a lax document into deterministic bytes, and see each mode and limit
//! refuse, on both targets.
#![forbid(unsafe_code)]

use thin_rust_cbor::{Error, Event, Kind, Limits, Mode, Policy, Reader, Writer};

const LIMITS: Limits = Limits {
    input: 64,
    output: 64,
    depth: 4,
    string: 16,
    events: 32,
};
const LAX: Policy<'_> = Policy {
    mode: Mode::Lax,
    tags: &[1],
};
const STRICT: Policy<'_> = Policy {
    mode: Mode::Deterministic,
    ..LAX
};

fn rewrite(input: &[u8], policy: Policy<'_>) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut reader = Reader::new(input, policy, LIMITS)?;
    let mut writer = Writer::new(&mut out, LIMITS);
    while let Some(token) = reader.next_event()? {
        writer.event(token.event)?;
    }
    writer.finish()?;
    Ok(out)
}

fn main() {
    // {"at": 1(1.5), "on": (_ "ye", "s")} with a double and a long head.
    let lax = b"\xa2\x62at\xc1\xfb\x3f\xf8\0\0\0\0\0\0\x78\x02on\x7f\x62ye\x61s\xff";
    let strict = b"\xa2\x62at\xc1\xf9\x3e\0\x62on\x63yes";
    assert_eq!(rewrite(lax, LAX).as_deref(), Ok(&strict[..]));
    assert_eq!(rewrite(strict, STRICT).as_deref(), Ok(&strict[..]));
    let refuse = |kind, offset| Err(Error { kind, offset });
    assert_eq!(rewrite(lax, STRICT), refuse(Kind::Float, 5));
    assert_eq!(
        rewrite(b"\x81\x81\x81\x81\x80", LAX),
        refuse(Kind::Depth, 4)
    );
    assert_eq!(rewrite(b"\xa2\x02\0\x01\0", LAX), refuse(Kind::KeyOrder, 3));

    assert_eq!(second_item(b"\x82\x01\x18\x2a"), Ok(Some((2, 4))));
    // A claimed length of 2^32 + 1 is over the string limit, so it is refused
    // before it is converted to a usize on any target.
    assert_eq!(
        rewrite(b"\x5b\0\0\0\x01\0\0\0\x01\xaa", LAX),
        refuse(Kind::String, 0)
    );
}

/// The byte range of the token after a head and one item.
fn second_item(input: &[u8]) -> Result<Option<(usize, usize)>, Error> {
    let mut reader = Reader::new(input, STRICT, LIMITS)?;
    assert_eq!(
        reader.next_event()?.map(|token| token.event),
        Some(Event::BeginArray(Some(2)))
    );
    reader.next_event()?;
    Ok(reader.next_event()?.map(|token| (token.start, token.end)))
}
