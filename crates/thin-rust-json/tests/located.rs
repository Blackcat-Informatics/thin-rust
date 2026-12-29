// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Each event carries the byte range of its token, and the reader keeps its
//! grammar, duplicate members and limits on the located path.
#![forbid(unsafe_code)]

use thin_rust_json::{Error, Event, Kind, Limits, Located, Reader};

/// Every located event with its token text, read to the end.
fn located(source: &str, limits: Limits) -> Result<Vec<(Located<'_>, &str)>, Error> {
    let mut reader = Reader::text(source, limits)?;
    let mut out = Vec::new();
    while let Some(item) = reader.next_located()? {
        let text = source.get(item.start..item.end).unwrap_or_default();
        out.push((item, text));
    }
    Ok(out)
}

#[test]
fn a_number_keeps_its_spelling_and_its_offset() -> Result<(), Error> {
    let source = " {\"a\" : -0.10E+2 , \"b\":7}";
    let found = located(source, Limits::default())?;
    let number = found
        .iter()
        .find(|(item, _)| matches!(item.event, Event::Number(_)))
        .ok_or(Error {
            kind: Kind::Syntax,
            offset: 0,
        })?;
    assert_eq!(number.0.event, Event::Number("-0.10E+2"));
    assert_eq!(number.0.start, 8);
    assert_eq!(number.1, "-0.10E+2");
    Ok(())
}

#[test]
fn each_token_is_its_own_range_and_separators_are_not_part_of_it() -> Result<(), Error> {
    let source = "[ \"x\" , true ,\n null ]";
    let texts: Vec<&str> = located(source, Limits::default())?
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    assert_eq!(texts, ["[", "\"x\"", "true", "null", "]"]);
    Ok(())
}

#[test]
fn duplicate_members_keep_their_order_and_their_own_offsets() -> Result<(), Error> {
    let source = "{\"k\":1,\"k\":2}";
    let keys: Vec<usize> = located(source, Limits::default())?
        .into_iter()
        .filter(|(item, _)| matches!(item.event, Event::Key(_)))
        .map(|(item, _)| item.start)
        .collect();
    assert_eq!(keys, [1, 7]);
    Ok(())
}

#[test]
fn the_depth_limit_refuses_on_the_located_path_at_the_same_offset() -> Result<(), Error> {
    let limits = Limits {
        depth: 2,
        ..Limits::default()
    };
    let source = "[[[1]]]";
    let mut plain = Reader::text(source, limits)?;
    let plain_refusal = loop {
        match plain.next_event() {
            Ok(Some(_)) => {}
            Ok(None) => break None,
            Err(error) => break Some(error),
        }
    };
    let located_refusal = located(source, limits).err();
    assert_eq!(located_refusal, plain_refusal);
    assert_eq!(located_refusal.map(|e| e.kind), Some(Kind::Depth));
    Ok(())
}
