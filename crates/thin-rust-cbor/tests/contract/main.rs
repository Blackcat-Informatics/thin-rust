// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The contract of the reader and the writer. The expected answers come from
//! the text, Appendix A and Appendix F of RFC 8949.
#![forbid(unsafe_code)]

mod appendix_a;
mod floats;
mod limits;
mod preserving;
mod refusals;
mod writer;

use thin_rust_cbor::{Error, Event, Limits, Mode, Policy, Reader, Writer};

/// Limits that no case reaches unless it lowers one.
const WIDE: Limits = Limits {
    input: usize::MAX,
    output: usize::MAX,
    depth: usize::MAX,
    string: usize::MAX,
    events: u64::MAX,
};

/// Every tag that Appendix A shows apart from the bignums.
const TAGS: &[u64] = &[0, 1, 23, 24, 32];

const LAX: Policy<'_> = Policy {
    mode: Mode::Lax,
    tags: TAGS,
};
const STRICT: Policy<'_> = Policy {
    mode: Mode::Deterministic,
    tags: TAGS,
};

#[expect(
    clippy::expect_used,
    reason = "a case that is not hexadecimal is a fault of the test"
)]
fn hex(text: &str) -> Vec<u8> {
    thin_rust_hex::decode(&text.replace(' ', "")).expect("the case is hexadecimal")
}

/// Read a whole document and pass each event on. The ranges must join.
fn read(
    input: &[u8],
    policy: Policy<'_>,
    limits: Limits,
    mut each: impl FnMut(Event<'_>),
) -> Result<(), Error> {
    let mut reader = Reader::new(input, policy, limits)?;
    let mut position = 0;
    while let Some(token) = reader.next_event()? {
        assert_eq!(token.start, position, "a gap or an overlap in {input:02x?}");
        assert!(token.end > token.start);
        position = token.end;
        each(token.event);
    }
    assert_eq!(position, input.len());
    Ok(())
}

fn check(input: &[u8], policy: Policy<'_>) -> Result<(), Error> {
    read(input, policy, WIDE, |_| {})
}

fn write(events: &[Event<'_>], limits: Limits) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut writer = Writer::new(&mut out, limits);
    for &event in events {
        writer.event(event)?;
    }
    writer.finish()?;
    Ok(out)
}

/// Read under one policy and write each event.
fn rewrite(input: &[u8], policy: Policy<'_>) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut writer = Writer::new(&mut out, WIDE);
    let mut written = Ok(());
    read(input, policy, WIDE, |event| {
        written = written.and_then(|()| writer.event(event));
    })?;
    written?;
    writer.finish()?;
    Ok(out)
}
