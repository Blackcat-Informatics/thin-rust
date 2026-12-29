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

fn cuts_preserve_empty_chunks_and_complete_input() {
    let input = b"abcdef";
    thin_rust_testkit::check_splits_at(input, [2, 3, 4], &input.to_vec(), |a, b| [a, b].concat());
    thin_rust_testkit::check_chunks(input, &[0, 2, 2, 6], &[0, 2, 0, 4, 0].to_vec(), |chunks| {
        chunks.map(<[u8]>::len).collect()
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn output_streams_keep_bytes_on_utf8_errors() {
    use thin_rust_testkit::text::{into_stderr_utf8, stderr_str, stdout_str};
    let output = std::process::Output {
        status: std::process::ExitStatus::default(),
        stdout: b"ok".to_vec(),
        stderr: vec![b'e', 0xff],
    };
    assert_eq!(stdout_str(&output), Ok("ok"));
    assert!(matches!(stderr_str(&output), Err(e) if e.valid_up_to() == 1));
    assert!(matches!(into_stderr_utf8(output), Err(e) if e.as_bytes() == [b'e', 0xff]));
}

#[expect(clippy::expect_used, reason = "each pair deliberately differs")]
fn snapshot_drift_is_exact_and_diagnostics_are_bounded() {
    use std::io::Write as _;
    use thin_rust_testkit::snapshot::{Comparison, Settings, Storage, compare};
    let old = b"a\nx\r\nlast\n";
    let new = b"a\nx\nlast";
    let mut stream = Comparison::new(old);
    for chunk in new.chunks(2) {
        assert!(stream.write_all(chunk).is_ok());
    }
    assert_eq!(stream.finish(), compare(old, new));
    let mut settings = Settings::new("frames", Storage::Resident(old));
    let diagnostic = settings
        .check(new)
        .expect_err("snapshot differs")
        .to_string();
    assert!(
        diagnostic.contains("byte 3, line 2")
            && diagnostic.contains(r#"- "x\r""#)
            && diagnostic.contains("no final newline"),
        "{diagnostic}"
    );
    settings.limit = 80;
    let large = "é".repeat(10_000);
    let message = settings
        .check(large.as_bytes())
        .expect_err("snapshot differs")
        .to_string();
    assert!(message.len() <= 80 && message.contains("[truncated]"));
    let long = format!("{large}x\n");
    settings.storage = Storage::Resident(long.as_bytes());
    settings.limit = 8192;
    let other = format!("{large}y\n");
    let window = settings
        .check(other.as_bytes())
        .expect_err("last letter differs")
        .to_string();
    assert!(window.contains("78 0a") && window.contains("79 0a"));
    assert!(!window.contains("no final newline"));
    let multiline = format!("{large}\ncontext\nbefore\n");
    settings.storage = Storage::Resident(multiline.as_bytes());
    let lines = settings
        .check(format!("{large}\ncontext\nafter\n").as_bytes())
        .expect_err("last line differs")
        .to_string();
    assert!(
        lines.contains(r#"- "before""#) && lines.contains(r#"+ "after""#),
        "{lines}"
    );
    settings.storage = Storage::Resident(&[0xff, 1]);
    settings.limit = 1024;
    assert!(
        settings
            .check(&[0xff, 2])
            .expect_err("snapshot differs")
            .to_string()
            .contains("ff 02")
    );
    let mut prefix = Comparison::new(old);
    assert!(prefix.write_all(b"a").is_ok());
    assert_eq!(prefix.finish(), compare(old, b"a"));
}

thin_rust_testkit::harness_main!(
    snapshot_drift_is_exact_and_diagnostics_are_bounded,
    cuts_preserve_empty_chunks_and_complete_input,
    #[cfg(not(target_arch = "wasm32"))]
    output_streams_keep_bytes_on_utf8_errors,
    the_core_sits_inside_every_level,
    a_dump_has_sixteen_octets_in_a_row_led_by_the_offset,
    a_dump_stops_on_the_first_writer_error,
);
