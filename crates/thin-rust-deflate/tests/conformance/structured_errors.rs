// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The codes and fields that structured inspection reports.

use crate::support::{Bits, SetLimit};
use thin_rust_deflate::{Error, GzipDecoder, Level, deflate, gzip, inflate};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError as _};

/// The code and the scalar fields of one visited value, in order.
#[derive(Default)]
struct Fields {
    code: &'static str,
    seen: Vec<(&'static str, String)>,
}

impl<'error> ErrorVisitor<'error> for Fields {
    fn variant(&mut self, code: &'static str) {
        self.code = code;
    }

    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>) {
        let text = match value {
            ErrorValue::ByteCount(count) => format!("{count} bytes"),
            ErrorValue::Unsigned(number) => number.to_string(),
            ErrorValue::Record(record) => {
                let mut inner = Self::default();
                record.visit(&mut inner);
                inner.code.to_owned()
            }
            _ => "another kind".to_owned(),
        };
        self.seen.push((name.unwrap_or_default(), text));
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {}

    fn end_list(&mut self) {}

    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}

    fn end_record(&mut self) {}
}

fn check(refused: &Result<Vec<u8>, Error>, code: &str, fields: &[(&str, &str)], shown: &str) {
    let Err(error) = refused else {
        unreachable!("{code} is refused")
    };
    let mut found = Fields::default();
    error.visit(&mut found);
    assert_eq!(found.code, code);
    let seen: Vec<_> = found.seen.iter().map(|(n, v)| (*n, v.as_str())).collect();
    assert_eq!(seen, fields);
    assert_eq!(error.to_string(), shown);
}

#[test]
fn a_refusal_reports_its_code_fields_and_offset() {
    let packed = deflate::compress(b"four", Level::NONE);
    check(
        &inflate::decompress_with_limit(&packed, 3),
        "deflate-limit-exceeded",
        &[("limit", "3 bytes"), ("offset", "8 bytes")],
        "decompressed output exceeds the 3-byte limit at input byte 8",
    );
    check(
        &inflate::decompress(&packed[..6]),
        "deflate-truncated",
        &[("offset", "6 bytes")],
        "input ended inside the stream at input byte 6",
    );
    let mut bits = Bits::default();
    bits.header(true, 1);
    bits.fixed(u32::from(b'x'));
    bits.fixed(257);
    bits.code(30, 5);
    check(
        &inflate::decompress(&bits.finish()),
        "deflate-invalid-distance-symbol",
        &[("symbol", "30"), ("offset", "2 bytes")],
        "distance symbol 30 does not occur in valid data at input byte 2",
    );
    check(
        &gzip::decompress(b"\x1f\x8b\x07"),
        "gzip-unsupported-method",
        &[("method", "7"), ("offset", "2 bytes")],
        "gzip compression method 7 is not deflate (8) at input byte 2",
    );
    // An extra field, a name and a comment of one byte each.
    let header = b"\x1f\x8b\x08\x1c\0\0\0\0\0\xff\x01\0xn\0c\0";
    let limits: [(SetLimit, _, _, _); 3] = [
        (
            GzipDecoder::set_extra_limit,
            "gzip-extra-limit-exceeded",
            "10 bytes",
            "gzip extra field exceeds the 0-byte limit at input byte 10",
        ),
        (
            GzipDecoder::set_name_limit,
            "gzip-name-limit-exceeded",
            "13 bytes",
            "gzip name exceeds the 0-byte limit at input byte 13",
        ),
        (
            GzipDecoder::set_comment_limit,
            "gzip-comment-limit-exceeded",
            "15 bytes",
            "gzip comment exceeds the 0-byte limit at input byte 15",
        ),
    ];
    for (set, code, offset, shown) in limits {
        let mut decoder = GzipDecoder::new();
        set(&mut decoder, 0);
        let mut out = Vec::new();
        let refused = decoder.feed_to_vec(header, &mut out).map(|_| out);
        check(
            &refused,
            code,
            &[("limit", "0 bytes"), ("offset", offset)],
            shown,
        );
    }
}

/// A record field names the alphabet of a code.
#[test]
fn a_refused_code_names_its_alphabet() {
    // Four symbols of the code-length code have one bit each.
    let mut bits = Bits::default();
    bits.header(true, 2);
    bits.put(0, 14);
    for _ in 0..4 {
        bits.put(1, 3);
    }
    check(
        &inflate::decompress(&bits.finish()),
        "deflate-oversubscribed-code",
        &[("alphabet", "deflate-code-length"), ("offset", "3 bytes")],
        "over-subscribed code-length code lengths at input byte 3",
    );
}
