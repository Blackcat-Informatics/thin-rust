// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Generated text and the readable form of bytes.

#![forbid(unsafe_code)]

use thin_rust_testkit::text::{hex_dump, nested, write_hex_dump};

fn the_core_sits_inside_every_level() {
    assert_eq!(nested("(", "x", ")", 3), "(((x)))");
    assert_eq!(nested("{", "x", "}", 0), "x");
}

fn a_dump_has_sixteen_octets_in_a_row_led_by_the_offset() {
    let bytes: Vec<u8> = (0..18).collect();
    assert_eq!(
        hex_dump(&bytes),
        "0000: 00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f\n0010: 10 11\n"
    );
    assert_eq!(hex_dump(&[]), "");
    let mut text = String::from("prefix\n");
    assert_eq!(write_hex_dump(&mut text, &[0xab, 1]), Ok(()));
    assert_eq!(text, "prefix\n0000: ab 01\n");
}

fn a_dump_stops_on_the_first_writer_error() {
    struct Closed;
    impl std::fmt::Write for Closed {
        fn write_str(&mut self, _: &str) -> std::fmt::Result {
            Err(std::fmt::Error)
        }
    }
    assert_eq!(write_hex_dump(&mut Closed, &[]), Ok(()));
    assert_eq!(write_hex_dump(&mut Closed, &[1]), Err(std::fmt::Error));
}

thin_rust_testkit::harness_main!(
    the_core_sits_inside_every_level,
    a_dump_has_sixteen_octets_in_a_row_led_by_the_offset,
    a_dump_stops_on_the_first_writer_error,
);
