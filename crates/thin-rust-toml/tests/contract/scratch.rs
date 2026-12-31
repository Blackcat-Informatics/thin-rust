// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage that outlives one document. A document read or written in reused storage
//! gives what the same document gives in fresh storage, and no name of an earlier
//! document is visible to it.

use crate::{READ, WRITE, read};
use thin_rust_toml::{
    Event, Form, Kind, Limit, Located, ReadError, ReadLimits, ReadScratch, Reader, ScalarKind,
    WriteLimits, WriteScratch, Writer,
};

/// The events and the first error of a document, read in `scratch`.
fn read_in(
    input: &[u8],
    scratch: ReadScratch,
) -> (Vec<Located<'_>>, Option<ReadError>, ReadScratch) {
    let mut reader = Reader::new_in(input, READ, scratch);
    let mut events = Vec::new();
    let mut error = None;
    loop {
        match reader.next_event() {
            Ok(Some(located)) => events.push(located),
            Ok(None) => break,
            Err(refusal) => {
                error = Some(refusal);
                break;
            }
        }
    }
    (events, error, reader.into_scratch())
}

/// Documents with repeated names, arrays of tables, inline tables and refusals.
const DOCUMENTS: [&str; 12] = [
    "[a]\nb = 1\n[a.c]\nd = 2",
    "[[items]]\nalpha = 1\nbeta = 2\n[[items]]\nalpha = 3\nbeta = 4",
    "x = { y = 1, z = [1, 2] }\n[t]\nx.w = 3",
    "[a]\n[a]",
    "[[a]]\n[a.b]\n[[a]]\n[a.b]\nc = 1",
    "b = 1\nb = 2",
    // An array of tables in each element of another one, with other tables between.
    "[[a]]\n[[a.b]]\nk = 1\n[[a.b]]\nk = 2\n[z]\nk = 1\n[[a]]\n[[a.b]]\nk = 3\n[z.y]\nk = 4",
    // The later element defines again what the earlier one did, but only once.
    "[[a]]\nk = 1\n[[a]]\nk = 2\nk = 3",
    // The names of the table between the elements stay defined.
    "[[a]]\nk = 1\n[z]\nk = 1\n[[a]]\nk = 2\n[z]",
    "[[a]]\n\"k\\u0041\".b = 1\n[[a]]\nkA.b = { c.d = 1, c.e = 2 }\nkA.f = 3",
    "[[a]]\nk = { x = 1 }\n[[a]]\nk = { x = 1, x = 2 }",
    "\"\\u0061\" = \"\\n\"\n'b'.\"\" = [{}, { a = [[]] }]\n[b]",
];

#[test]
fn a_document_read_in_reused_storage_gives_the_events_of_a_fresh_read() {
    let mut scratch = ReadScratch::new();
    for document in DOCUMENTS.iter().chain(DOCUMENTS.iter().rev()) {
        let (fresh, fresh_error) = read(document.as_bytes(), READ);
        let (reused, reused_error, back) = read_in(document.as_bytes(), scratch);
        assert_eq!(
            (&reused, &reused_error),
            (&fresh, &fresh_error),
            "{document:?}"
        );
        scratch = back;
    }
}

#[test]
fn a_name_of_an_earlier_document_is_not_defined_in_the_next() {
    // Both define `[a]`, which the second may do only if the first one's name is forgotten.
    let scratch = ReadScratch::new();
    let (_, first_error, scratch) = read_in(b"[a]\nb = 1", scratch);
    assert_eq!(first_error, None);
    let (fresh, _) = read(b"[a]\nb = 2", READ);
    let (events, second_error, _) = read_in(b"[a]\nb = 2", scratch);
    assert_eq!(second_error, None);
    assert_eq!(events, fresh);
}

#[test]
fn a_refused_document_leaves_storage_that_reads_the_next_one_correctly() {
    let scratch = ReadScratch::new();
    let (_, error, scratch) = read_in(b"[a]\n[a]", scratch);
    assert!(error.is_some());
    let (fresh, fresh_error) = read(b"[a]\nb = 1", READ);
    let (reused, reused_error, _) = read_in(b"[a]\nb = 1", scratch);
    assert_eq!((reused, reused_error), (fresh, fresh_error));
}

#[test]
fn a_document_written_in_reused_storage_matches_a_fresh_write() {
    let mut scratch = WriteScratch::new();
    for document in DOCUMENTS {
        let (events, error) = read(document.as_bytes(), READ);
        if error.is_some() {
            continue;
        }
        let mut fresh_out = String::new();
        let mut fresh = Writer::new(&mut fresh_out, WRITE);
        for located in &events {
            fresh.event(located.event).unwrap();
        }
        fresh.finish().unwrap();

        let mut reused_out = String::new();
        let mut writer = Writer::new_in(&mut reused_out, WRITE, scratch);
        for located in &events {
            writer.event(located.event).unwrap();
        }
        let (result, back) = writer.finish_into();
        result.unwrap();
        assert_eq!(reused_out, fresh_out, "{document:?}");
        scratch = back;
    }
}

#[test]
fn released_storage_has_no_capacity() {
    let mut scratch = ReadScratch::new();
    let (_, _, back) = read_in(DOCUMENTS[1].as_bytes(), scratch);
    scratch = back;
    let before = scratch.capacity_bytes();
    assert!(before > 0);
    scratch.release_capacity();
    assert_eq!(scratch.capacity_bytes(), 0);

    let mut out = String::new();
    let mut writer = Writer::new_in(&mut out, WRITE, WriteScratch::new());
    for located in read(DOCUMENTS[1].as_bytes(), READ).0 {
        writer.event(located.event).unwrap();
    }
    let (_, mut scratch) = writer.finish_into();
    assert!(scratch.capacity_bytes() > 0);
    scratch.release_capacity();
    assert_eq!(scratch.capacity_bytes(), 0);
}

/// INVARIANT: the account of names counts each definition, although a later element
/// uses the storage of an earlier one, and it starts at zero in each document.
#[test]
fn reused_storage_does_not_lower_the_account_of_names() {
    // `a` once and `key` in each of three elements.
    let input = b"[[a]]\nkey = 1\n[[a]]\nkey = 1\n[[a]]\nkey = 1";
    let exact = 17 + 3 * 19;
    let mut read_scratch = ReadScratch::new();
    let mut write_scratch = WriteScratch::new();
    for retained_bytes in [exact, exact - 1, exact] {
        let limits = ReadLimits {
            retained_bytes,
            ..READ
        };
        let mut reader = Reader::new_in(input, limits, read_scratch);
        let mut out = String::new();
        let limits = WriteLimits {
            retained_bytes,
            ..WRITE
        };
        let mut writer = Writer::new_in(&mut out, limits, write_scratch);
        let refusal = loop {
            match reader.next_event() {
                Ok(Some(located)) => writer.event(located.event).unwrap(),
                Ok(None) => break None,
                Err(error) => break Some((error.kind, error.offset)),
            }
        };
        let limit = Kind::Limit {
            limit: Limit::RetainedBytes,
            attempted: exact,
        };
        let expected = (retained_bytes < exact).then_some((limit, 34));
        assert_eq!(refusal, expected);
        read_scratch = reader.into_scratch();
        if refusal.is_some() {
            // The writer meets the same limit at the value of the last key, which
            // it then does not write.
            for event in [
                Event::KeyValue,
                Event::KeySegment {
                    form: Form::Bare,
                    source: "key",
                },
            ] {
                writer.event(event).unwrap();
            }
            let value = Event::Scalar {
                kind: ScalarKind::Integer,
                source: "1",
            };
            assert_eq!(writer.event(value).map_err(|error| error.kind), Err(limit));
        }
        let (finished, back) = writer.finish_into();
        assert_eq!(finished.is_err(), refusal.is_some());
        assert!(out.ends_with(if refusal.is_some() {
            "\nkey"
        } else {
            "key = 1\n"
        }));
        write_scratch = back;
    }
}

/// INVARIANT: a name reserves less than a quarter more than its own bytes, and the lists
/// of freed names do not grow with the longest one, so a document with one name of a
/// million bytes reserves about the size of that name, and not eight times it.
#[test]
fn a_freed_long_name_reserves_about_its_own_bytes() {
    let long = "k".repeat(1_000_000);
    let document = format!("[[a]]\n{long} = 1\n[[a]]\nx = 1\n");
    let (_, error, scratch) = read_in(document.as_bytes(), ReadScratch::new());
    assert!(error.is_none(), "{error:?}");
    assert!(
        scratch.capacity_bytes() < 3_000_000,
        "the storage holds {} bytes for a name of 1000000 bytes",
        scratch.capacity_bytes()
    );
}

/// INVARIANT: a repeated element takes the storage of the one before. It holds for names of
/// every length, for several freed names of one length, for names that an open inline table
/// has too, and for names below a dotted key.
#[test]
fn a_repeated_element_keeps_its_storage_flat() {
    let capacity = |body: &str, elements: usize| {
        let element = format!("[[a]]\n{body}\n");
        let (_, error, scratch) = read_in(element.repeat(elements).as_bytes(), ReadScratch::new());
        assert!(error.is_none(), "{error:?}");
        scratch.capacity_bytes()
    };
    let long = [63, 64, 65, 255, 256, 257].map(|length| format!("{} = 1", "k".repeat(length)));
    let shapes = [
        "ab = 1\ncd = 1\nef = 1",
        "y = {x = 1, z = 2}\nx = 1\nz = 1",
        "c.d = 1\nc.e.f = 1",
    ];
    for body in long.iter().map(String::as_str).chain(shapes) {
        assert_eq!(capacity(body, 2000), capacity(body, 1000), "{body}");
    }
}
