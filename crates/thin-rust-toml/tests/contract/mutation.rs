// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{READ, corpus, read, round_trip};
use thin_rust_testkit::rng::SplitMix64;

/// Bytes with a meaning in TOML, so that an edit often stays near valid input.
const MARKS: &[u8] = b"\"'\\[]{}=.,#\n\r\t -+_:0159aeTtxuZ\x00\x7f\xc3\xa9";

/// INVARIANT: no input makes the reader panic, report a place outside the input
/// or accept what does not survive a round trip.
#[test]
fn a_damaged_document_is_refused_or_survives() {
    let mut random = SplitMix64::new(1);
    let mut accepted = 0;
    for case in 0..10_000 {
        let document = corpus::DOCUMENTS[random.below_usize(corpus::DOCUMENTS.len())];
        let mut input = document.as_bytes().to_vec();
        for _ in 0..=random.below(4) {
            let byte = if random.below(4) == 0 {
                random.next_u64().to_le_bytes()[0]
            } else {
                MARKS[random.below_usize(MARKS.len())]
            };
            let at = random.below_usize(input.len() + 1);
            match random.below(3) {
                0 if at < input.len() => {
                    input.remove(at);
                }
                1 if at < input.len() => input[at] = byte,
                _ => input.insert(at, byte),
            }
        }
        // `read` checks the ranges and the order of the starts.
        if let Some(error) = read(&input, READ).1 {
            assert!(error.offset <= input.len(), "case {case}: {error:?}");
            assert!(error.place.is_some(), "case {case}: {error:?}");
        } else {
            accepted += 1;
            round_trip(std::str::from_utf8(&input).expect("an accepted input is UTF-8"));
        }
    }
    // Both outcomes must occur for the test to say anything about them.
    assert!((1_000..9_000).contains(&accepted), "{accepted} accepted");
}
