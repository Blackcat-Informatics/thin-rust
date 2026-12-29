// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read the tokens of a pointer, read one token back in a caller buffer and
//! observe a refusal with its offset.

#![forbid(unsafe_code)]

use thin_rust_json_pointer::{PointerError, Tokens, decode_token_to_slice, validate};

fn main() {
    let Ok(mut tokens) = Tokens::new("/a~1b/m~0n") else {
        unreachable!("the pointer is valid")
    };
    let mut name = [0; 4];
    let Some(raw) = tokens.next() else {
        unreachable!("the pointer has a first token")
    };
    assert_eq!(decode_token_to_slice(raw, &mut name), Ok(3));
    assert_eq!(&name[..3], b"a/b");
    assert_eq!(tokens.next(), Some("m~0n"));

    assert_eq!(
        validate("/a~2"),
        Err(PointerError::InvalidEscape {
            offset: 2,
            byte: b'2'
        })
    );
    assert_eq!(
        validate("a/b"),
        Err(PointerError::MissingSlash { offset: 0 })
    );
}
