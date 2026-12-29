// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Locate a line ending and check a byte class on raw input.

#![forbid(unsafe_code)]

use thin_rust_byte_search::{find_byte, find_byte_in, find_byte2};

fn main() {
    let input = b"line\r\nnext";
    assert_eq!(find_byte(input, b'\n'), Some(5));
    assert_eq!(find_byte2(input, b'\n', b'\r'), Some(4));
    assert_eq!(find_byte2(b"next", b'\n', b'\r'), None);

    let mut long = [b'x'; 43];
    long[29] = b'\r';
    long[42] = b'\n';
    assert_eq!(find_byte(&long, b'\n'), Some(42));
    assert_eq!(find_byte2(&long, b'\n', b'\r'), Some(29));
    assert_eq!(find_byte2(&long, 0, 255), None);

    assert_eq!(
        thin_rust_byte_search::find_byte2_or_below(&long, 0, 255, 32),
        Some(29)
    );
    let mut members = [false; 256];
    members[usize::from(b'\r')] = true;
    members[usize::from(b'\n')] = true;
    assert_eq!(find_byte_in(input, &members), Some(4));
}
