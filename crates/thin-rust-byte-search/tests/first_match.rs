// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Protect first-match ordering and absence across the search forms.

#![forbid(unsafe_code)]

use thin_rust_byte_search::{find_byte, find_byte_in, find_byte2, find_byte2_or_below};

#[test]
fn returns_the_first_offset_relative_to_the_slice() {
    let input = b"\nline\r\nnext\n";

    assert_eq!(find_byte(&input[1..], b'\n'), Some(5));
    assert_eq!(find_byte2(&input[1..], b'\n', b'\r'), Some(4));
    assert_eq!(find_byte2(&input[1..], b'\r', b'\n'), Some(4));
    assert_eq!(find_byte2(&input[1..], b'\n', b'\n'), Some(5));
}

#[test]
fn accepts_the_entire_byte_range_in_a_class() {
    let mut members = [false; 256];
    members[0] = true;
    members[255] = true;

    assert_eq!(find_byte_in(&[7, 255, 0], &members), Some(1));
    assert_eq!(find_byte_in(&[0, 255], &members), Some(0));
}

#[test]
fn returns_none_for_empty_slices_and_absent_matches() {
    let members = [false; 256];
    for input in [b"".as_slice(), b"abc"] {
        assert_eq!(find_byte(input, b'0'), None);
        assert_eq!(find_byte2(input, b'0', b'1'), None);
        assert_eq!(find_byte_in(input, &members), None);
    }
}

#[test]
fn finds_the_earliest_match_across_blocks_and_the_tail() {
    let mut bytes = [0xff; 67];
    let input = &mut bytes[1..];
    input[31] = 0x81;
    input[32] = 0x80;
    input[48] = 0;
    input[65] = 1;
    assert_eq!(find_byte2_or_below(input, 0x80, 0x80, 32), Some(32));
    assert_eq!(find_byte2_or_below(input, 1, 2, 32), Some(48));
    assert_eq!(find_byte2_or_below(input, 1, 2, 0), Some(65));
    assert_eq!(find_byte2_or_below(&input[..32], 1, 2, 0x81), None);
    assert_eq!(find_byte2_or_below(&input[..32], 1, 2, 0x82), Some(31));
    assert_eq!(find_byte2_or_below(&[], 1, 2, 255), None);

    assert_eq!(find_byte(input, 0x80), Some(32));
    assert_eq!(find_byte(input, 1), Some(65));
    assert_eq!(find_byte(input, 0x7f), None);
    assert_eq!(find_byte2(input, 0, 0x80), Some(32));
    assert_eq!(find_byte2(input, 0x80, 0x80), Some(32));
    assert_eq!(find_byte2(input, 0x7f, 1), Some(65));
    assert_eq!(find_byte2(input, 0x7f, 0x82), None);
}

/// The first offset whose byte satisfies `matches`, found by a plain scan.
fn naive(input: &[u8], matches: impl Fn(u8) -> bool) -> Option<usize> {
    input.iter().position(|&byte| matches(byte))
}

#[test]
fn every_form_matches_a_byte_by_byte_search_at_each_length_and_position() {
    let mut members = [false; 256];
    members[0x7f] = true;
    members[0x80] = true;
    for length in 0..=130 {
        // Absence: no byte is a member of any form.
        let absent = vec![0x81; length];
        assert_eq!(find_byte(&absent, 0x80), None, "absent {length}");
        assert_eq!(find_byte2(&absent, 0x7f, 0x80), None, "absent {length}");
        assert_eq!(find_byte_in(&absent, &members), None, "absent {length}");
        for at in 0..length {
            // A later member of the same input must not win over an earlier one.
            for member in [0x7f, 0x80] {
                let mut input = vec![0x81; length];
                input[at] = member;
                input[length - 1] = 0x80;
                let is_member = |byte: u8| byte == 0x7f || byte == 0x80;
                assert_eq!(
                    find_byte(&input, member),
                    naive(&input, |byte| byte == member),
                    "one {length} {at}"
                );
                assert_eq!(
                    find_byte2(&input, 0x7f, 0x80),
                    naive(&input, is_member),
                    "two {length} {at}"
                );
                assert_eq!(
                    find_byte_in(&input, &members),
                    naive(&input, |byte| members[usize::from(byte)]),
                    "class {length} {at}"
                );
                assert_eq!(
                    find_byte2_or_below(&input, 0x7f, 0x80, 0),
                    naive(&input, is_member),
                    "two or below {length} {at}"
                );
            }
        }
    }
}
