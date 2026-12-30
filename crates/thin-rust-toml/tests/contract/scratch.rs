// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage that outlives one document. A document read or written in reused storage
//! gives what the same document gives in fresh storage, and no name of an earlier
//! document is visible to it.

use crate::{READ, WRITE, read};
use thin_rust_toml::{Located, ReadError, ReadScratch, Reader, WriteScratch, Writer};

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
const DOCUMENTS: [&str; 6] = [
    "[a]\nb = 1\n[a.c]\nd = 2",
    "[[items]]\nalpha = 1\nbeta = 2\n[[items]]\nalpha = 3\nbeta = 4",
    "x = { y = 1, z = [1, 2] }\n[t]\nx.w = 3",
    "[a]\n[a]",
    "[[a]]\n[a.b]\n[[a]]\n[a.b]\nc = 1",
    "b = 1\nb = 2",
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
fn released_capacity_is_smaller_than_the_capacity_it_gives_back() {
    let mut scratch = ReadScratch::new();
    let (_, _, back) = read_in(DOCUMENTS[1].as_bytes(), scratch);
    scratch = back;
    let before = scratch.capacity_bytes();
    assert!(before > 0);
    scratch.release_capacity();
    assert!(scratch.capacity_bytes() < before, "{before}");
}
