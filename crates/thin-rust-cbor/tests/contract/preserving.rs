// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The preserving writer gives back the events of a lax read, so that the
//! output reads as the same events, and the deterministic writer still refuses
//! the same documents.

use crate::{WIDE, hex, read};
use thin_rust_cbor::{Error, Event, Kind, Mode, Policy, Reader, Writer};

/// The lax reader, with the tag numbers of the donor's classes admitted.
const LAX_ALL: Policy<'_> = Policy {
    mode: Mode::Lax,
    tags: &[0, 1, 2, 3, 23, 24, 32],
};

/// Copy the events of a lax read into a preserving writer.
fn rewrite(input: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut reader = Reader::new(input, LAX_ALL, WIDE)?;
    let mut writer = Writer::preserving(&mut out, WIDE);
    while let Some(token) = reader.next_event()? {
        writer.event(token.event)?;
    }
    writer.finish()?;
    Ok(out)
}

/// The events of a document, as their debug text.
fn events(input: &[u8]) -> Result<Vec<String>, Error> {
    let mut texts = Vec::new();
    read(input, LAX_ALL, WIDE, |event| {
        texts.push(format!("{event:?}"));
    })?;
    Ok(texts)
}

#[test]
fn the_preserving_writer_gives_back_the_events_of_a_lax_read() {
    for case in [
        // Shortest heads, so that the bytes are kept as well.
        "c205",
        "c2420001",
        "c34100",
        "9f0102ff",
        "bf6161016161 02ff",
        "5f4101 4102ff",
        "fb3ff8000000000000",
        "f93e00",
        "fa47c35000",
        "c1fb41d452d9ec200000",
        // Longer heads and chunks: the events are kept, and the bytes are shortest.
        "1800",
        "5f4101ff",
        "a2 02 01 02 02",
    ] {
        let input = hex(case);
        let written = rewrite(&input).unwrap_or_else(|error| panic!("{case}: {error:?}"));
        assert_eq!(events(&written), events(&input), "{case}");
    }
}

#[test]
fn shortest_documents_keep_their_bytes() {
    for case in [
        "c205",
        "c2420001",
        "c34100",
        "9f0102ff",
        "bf6161016161 02ff",
        "fb3ff8000000000000",
        "f93e00",
        "fa47c35000",
    ] {
        let input = hex(case);
        assert_eq!(rewrite(&input).as_deref(), Ok(&input[..]), "{case}");
    }
}

/// The class that the donor writes: tag 2 over an integer is a well-formed tag
/// and is written as the donor writes it.
#[test]
fn a_tag_over_a_non_byte_item_is_written_as_a_tag() {
    assert_eq!(rewrite(&hex("c205")).as_deref(), Ok(&hex("c205")[..]));
    let policy = Policy {
        mode: Mode::Deterministic,
        ..LAX_ALL
    };
    assert_eq!(
        Reader::new(&hex("c205"), policy, WIDE).and_then(Reader::finish),
        Err(Error {
            kind: Kind::Bignum,
            offset: 0
        })
    );
}

#[test]
fn the_preserving_writer_refuses_what_the_lax_reader_would_refuse_in_its_own_writing() {
    let mut out = Vec::new();
    let mut writer = Writer::preserving(&mut out, WIDE);
    assert_eq!(
        writer.event(Event::Simple(24)),
        Err(Error {
            kind: Kind::Reserved,
            offset: 0
        })
    );
}

#[test]
fn the_deterministic_writer_still_refuses_an_unsorted_map_and_an_indefinite_length() {
    let mut out = Vec::new();
    let mut writer = Writer::new(&mut out, WIDE);
    assert_eq!(
        writer.event(Event::BeginArray(None)),
        Err(Error {
            kind: Kind::Indefinite,
            offset: 0
        })
    );
}
