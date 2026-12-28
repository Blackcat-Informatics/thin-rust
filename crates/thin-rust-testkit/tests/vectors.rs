// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Frozen differential vectors: a recorded file replays, any one-byte edit to
//! it is caught by its own digest, a disagreeing implementation is named at
//! its first differing record, and the field encoding round-trips with one
//! spelling per value.

#![forbid(unsafe_code)]
#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::string_slice,
    reason = "a case fails by a panic, and the text is ASCII"
)]

use thin_rust_testkit::vectors::{
    self, Recorder, VectorError, VectorFile, VerifiedVectors, decode_bytes, decode_str,
    encode_bytes, encode_str,
};

/// A small recorded file: input, then the answer of `str::to_uppercase`.
fn recorded() -> String {
    let mut recorder = Recorder::new();
    recorder
        .comment("Uppercase answers, recorded as a fixture.")
        .expect("comment")
        .comment("")
        .expect("blank comment")
        .header("oracle", "str::to_uppercase")
        .expect("header");
    for input in ["", "abc", "a b", "#hash", "tab\there", "é", "back\\slash"] {
        recorder
            .record(&[encode_str(input), encode_str(&input.to_uppercase())])
            .expect("record");
    }
    recorder.render()
}

fn a_recorded_file_parses_and_replays() {
    let text = recorded();
    let file = VectorFile::parse(&text).expect("a freshly recorded file verifies");
    assert_eq!(file.header("oracle"), Some("str::to_uppercase"));
    assert_eq!(file.header(vectors::COUNT_KEY), Some("7"));
    assert_eq!(file.records().len(), 7);
    let replayed = file
        .replay(1, |inputs| {
            let input = decode_str(inputs[0]).expect("decodes");
            vec![encode_str(&input.to_uppercase())]
        })
        .expect("the same implementation agrees");
    assert_eq!(replayed, 7);
    let checked = VerifiedVectors::parse(&text).expect("verified");
    let mut outputs = [String::from("old answer")];
    let mut scratch = Vec::new();
    assert_eq!(
        checked.replay_into(1, &mut outputs, |inputs, outputs| {
            let input = vectors::decode_str_into(inputs[0], &mut scratch).expect("text");
            vectors::encode_str_into(&input.to_uppercase(), &mut outputs[0]);
        }),
        Ok(7)
    );
}

fn borrowed_records_keep_physical_lines_and_require_the_whole_file() {
    let mut recorder = Recorder::new();
    recorder.header("source", "test").expect("header");
    recorder.record(&["é", "\\0"]).expect("text");
    recorder.record(&["\\xff", "a"]).expect("bytes");
    let mut text = String::from("# first\n");
    recorder.render_into(&mut text);
    let text = text
        .replace("\\xff", "# middle\n\\xff")
        .replace('\n', "\r\n");
    let checked = VerifiedVectors::parse(&text).expect("valid digest");
    assert_eq!(checked.header("source"), Some("test"));
    assert_eq!(checked.len(), 2);
    let compact = checked.clone().into_compact();
    assert_eq!(compact.header("source"), Some("test"));
    assert_eq!(compact.len(), 2);
    let indexed = VectorFile::load(&text);
    for ((record, row), line) in checked.records().zip(indexed.records()).zip([5, 7]) {
        assert_eq!((record.line, row.line), (line, line));
        assert!(record.fields().eq(row.fields.iter().copied()));
        assert_eq!(
            record.fields_array::<2>().expect("two fields").as_slice(),
            row.fields
        );
        assert_eq!(
            record.fields_array::<1>(),
            Err(vectors::FieldCount {
                line,
                expected: 1,
                actual: 2,
            })
        );
        assert_eq!(
            record.fields_array::<3>(),
            Err(vectors::FieldCount {
                line,
                expected: 3,
                actual: 2,
            })
        );
    }
    assert_eq!(checked.records().count(), 2);
    for (position, row) in indexed.records().iter().enumerate().rev() {
        let record = compact.get(position).expect("body record");
        assert_eq!(record.line, row.line);
        assert_eq!(record.fields, row.fields);
    }
    assert!(compact.get(2).is_none());
    let digest = checked.header(vectors::DIGEST_KEY).expect("digest");
    let uppercase = digest.to_ascii_uppercase();
    assert_eq!(
        VerifiedVectors::parse(&text.replace(digest, &uppercase)).expect_err("lowercase required"),
        VectorError::DigestMismatch {
            declared: uppercase,
            actual: digest.to_owned()
        }
    );
    assert!(matches!(
        VerifiedVectors::parse(&text.replace("vector-count: 2", "vector-count: 1")),
        Err(VectorError::CountMismatch {
            declared: 1,
            actual: 2
        })
    ));
    assert_eq!(
        VerifiedVectors::parse(&format!("{text}# source: extra")).expect_err("duplicate at end"),
        VectorError::DuplicateHeader("source".to_owned())
    );
}

fn compact_replay_preserves_ragged_rows_and_reports_short_inputs() {
    let mut recorder = Recorder::new();
    let empty = recorder.render();
    let index = VerifiedVectors::parse(&empty)
        .expect("empty file")
        .into_compact();
    assert!(index.get(0).is_none());
    assert_eq!(index.replay(1, |_| panic!("no records")), Ok(0));

    recorder.record(&["first"]).expect("short row");
    recorder.record(&["a", "b", "ab"]).expect("complete row");
    recorder.record(&["last", "row"]).expect("no answer");
    let text = recorder.render();
    let compact = VerifiedVectors::parse(&text)
        .expect("verified")
        .into_compact();
    assert_eq!(compact.get(1).expect("middle row").fields, ["a", "b", "ab"]);
    let answer = |fields: &[&str]| vec![format!("{}{}", fields[0], fields[1])];
    let error = compact
        .replay(2, answer)
        .expect_err("first and last differ");
    assert_eq!(error.first_line(), 3);
    assert_eq!(error.mismatches(), 2);
    let verified = VerifiedVectors::parse(&text).expect("ragged fixture");
    let streamed = verified.replay_into(2, &mut [String::new()], |fields, out| {
        out[0].push_str(fields[0]);
        out[0].push_str(fields[1]);
    });
    assert_eq!(streamed, Err(error.clone()));
    assert_eq!(VectorFile::load(&text).replay(2, answer), Err(error));
}

fn the_digest_is_the_sha256_of_the_body_lines() {
    let text = recorded();
    let body: String = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .flat_map(|line| [line, "\n"])
        .collect();
    let file = VectorFile::parse(&text).expect("verifies");
    assert_eq!(
        file.header(vectors::DIGEST_KEY),
        Some(vectors::sha256_hex(body.as_bytes()).as_str())
    );
    // FIPS 180-4 known answers, so the digest is the real SHA-256.
    assert_eq!(
        vectors::sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        vectors::sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

fn every_one_byte_edit_of_the_body_fails_the_self_hash_check() {
    let text = recorded();
    let body_start = text
        .match_indices('\n')
        .map(|(index, _)| index + 1)
        .find(|&index| !text[index..].starts_with('#'))
        .expect("a body");
    let bytes = text.as_bytes();
    let mut checked = 0;
    for position in body_start..bytes.len() {
        if bytes[position] == b'\n' || !bytes[position].is_ascii() {
            continue;
        }
        let mut edited = bytes.to_vec();
        edited[position] = if bytes[position] == b'A' { b'B' } else { b'A' };
        let edited = String::from_utf8(edited).expect("an ASCII substitution stays UTF-8");
        let error = VectorFile::parse(&edited).expect_err("an edited record is caught");
        assert!(
            matches!(error, VectorError::DigestMismatch { .. }),
            "edit at byte {position}: {error}"
        );
        checked += 1;
    }
    assert!(checked > 40, "the body was swept ({checked} edits)");
}

fn a_removed_record_fails_the_count_and_an_unedited_file_passes() {
    let text = recorded();
    let last_line_start = text.trim_end_matches('\n').rfind('\n').expect("lines") + 1;
    let truncated = &text[..last_line_start];
    assert!(matches!(
        VectorFile::parse(truncated),
        Err(VectorError::CountMismatch {
            declared: 7,
            actual: 6
        })
    ));
    VectorFile::parse(&text).expect("the unedited neighbour verifies");
}

fn a_missing_digest_header_is_refused() {
    let text = recorded();
    let without: String = text
        .lines()
        .filter(|line| !line.starts_with("# body-sha256: "))
        .flat_map(|line| [line, "\n"])
        .collect();
    assert_eq!(
        VectorFile::parse(&without).expect_err("refused"),
        VectorError::MissingHeader(vectors::DIGEST_KEY)
    );
}

fn a_disagreement_names_the_first_differing_record() {
    let text = recorded();
    let file = VectorFile::parse(&text).expect("verifies");
    // An "implementation" that forgets to uppercase non-ASCII.
    let mismatch = file
        .replay(1, |inputs| {
            let input = decode_str(inputs[0]).expect("decodes");
            vec![encode_str(&input.to_ascii_uppercase())]
        })
        .expect_err("the accented record differs");
    assert_eq!(mismatch.mismatches(), 1);
    let first_body_line = text
        .lines()
        .position(|line| !line.starts_with('#'))
        .expect("body")
        + 1;
    assert_eq!(mismatch.first_line(), first_body_line + 5);
    let report = mismatch.to_string();
    assert!(
        report.contains("1 of 7 frozen vectors disagree"),
        "{report}"
    );
    assert!(report.contains("\"É\""), "{report}");
    assert!(report.contains("\"é\""), "{report}");
}

fn the_field_encoding_round_trips_with_one_spelling() {
    for text in [
        "",
        "plain",
        " ",
        "\\",
        "\\0",
        "#",
        "a\tb\nc\r",
        "é\u{7f}",
        "\u{0}",
    ] {
        let encoded = encode_str(text);
        assert!(!encoded.contains(['\t', '\n', '\r', ' ']), "{encoded:?}");
        assert!(!encoded.starts_with('#'), "{encoded:?}");
        assert_eq!(decode_str(&encoded).expect("decodes"), text, "{encoded:?}");
    }
    assert_eq!(encode_str(""), vectors::EMPTY_FIELD);
    assert_eq!(
        encode_str("\\0"),
        "\\\\0",
        "a literal backslash-zero is not the empty field"
    );
    let bytes: Vec<u8> = (0..=255).collect();
    let encoded = encode_bytes(&bytes);
    assert!(encoded.is_ascii());
    assert_eq!(decode_bytes(&encoded).expect("decodes"), bytes);
}

fn a_second_spelling_of_a_field_is_refused_and_the_canonical_one_accepted() {
    for (bad, good) in [
        ("a b", "a\\x20b"),
        ("\\x41", "A"),
        ("\\x5c", "\\\\"),
        ("\\xE9", "\\xe9"),
        ("", "\\0"),
        ("a\\0", "a0"),
        ("\\q", "q"),
        ("\\x4", "\\x7f"),
    ] {
        assert!(decode_bytes(bad).is_err(), "{bad:?} must be refused");
        decode_bytes(good).unwrap_or_else(|error| panic!("{good:?} must be accepted: {error}"));
    }
    // A text field writes non-ASCII verbatim; a byte-string field escapes it.
    assert!(decode_str("\\xc3\\xa9").is_err());
    assert_eq!(decode_str("é").expect("verbatim"), "é");
    assert!(decode_bytes("é").is_err());
    let mut scratch = Vec::new();
    let plain = String::from("é");
    let decoded = vectors::decode_str_into(&plain, &mut scratch).expect("text");
    assert!(std::ptr::eq(decoded, plain.as_str()));
    let mut escaped = String::from("prefix:");
    vectors::encode_bytes_into(plain.as_bytes(), &mut escaped);
    assert_eq!(escaped, "prefix:\\xc3\\xa9");
    assert_eq!(
        vectors::decode_bytes_into(&escaped[7..], &mut scratch),
        Ok(plain.as_bytes())
    );
    assert!(vectors::decode_bytes_into("prefix\\xE9", &mut scratch).is_err());
    assert_eq!(scratch, []);
    assert!(vectors::decode_bytes_into("é", &mut scratch).is_err());
    assert_eq!(decode_bytes("\\xc3\\xa9").expect("escaped"), "é".as_bytes());
}

fn the_recorder_refuses_unencoded_fields_and_accepts_encoded_ones() {
    let mut recorder = Recorder::new();
    assert!(recorder.record(&["raw field"]).is_err());
    assert!(recorder.record(&["#comment-like"]).is_err());
    assert!(recorder.record::<&str>(&[]).is_err());
    assert!(recorder.header(vectors::COUNT_KEY, "1").is_err());
    assert!(recorder.header("Bad Key", "1").is_err());
    recorder
        .record(&[encode_str("raw field"), encode_bytes(&[0xff, b'#'])])
        .expect("encoded fields are accepted");
    let text = recorder.render();
    assert_eq!(
        recorder
            .record(&["good", "é\\xff"])
            .expect_err("mixed encodings"),
        decode_bytes("é\\xff").expect_err("a byte field escapes non-ASCII")
    );
    assert_eq!(
        recorder.render(),
        text,
        "a bad field appends no part of a row"
    );
    let file = VectorFile::parse(&text).expect("verifies");
    assert_eq!(file.records()[0].fields, ["raw\\x20field", "\\xff\\x23"]);
}

thin_rust_testkit::harness_main!(
    a_recorded_file_parses_and_replays,
    borrowed_records_keep_physical_lines_and_require_the_whole_file,
    compact_replay_preserves_ragged_rows_and_reports_short_inputs,
    the_digest_is_the_sha256_of_the_body_lines,
    every_one_byte_edit_of_the_body_fails_the_self_hash_check,
    a_removed_record_fails_the_count_and_an_unedited_file_passes,
    a_missing_digest_header_is_refused,
    a_disagreement_names_the_first_differing_record,
    the_field_encoding_round_trips_with_one_spelling,
    a_second_spelling_of_a_field_is_refused_and_the_canonical_one_accepted,
    the_recorder_refuses_unencoded_fields_and_accepts_encoded_ones,
);
