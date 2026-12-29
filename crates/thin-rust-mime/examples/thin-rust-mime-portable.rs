// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! List the parts of a message under limits that the caller sets, and write the
//! message back from its events.

#![forbid(unsafe_code)]

use thin_rust_mime::{ContentType, Event, Limits, MimeError, Open, Reader};

const MESSAGE: &[u8] = b"Subject: Report\r\n\
    Content-Type: multipart/mixed; boundary=\"cut here\"\r\n\r\n\
    --cut here\r\n\r\nHello.\r\n\
    --cut here\r\nContent-Type: text/csv; charset=utf-8\r\n\r\na,b\r\n\r\n\
    --cut here--\r\n";

fn main() -> Result<(), MimeError> {
    let limits = Limits {
        message: 1024,
        header_line: 998,
        fields: 16,
    };
    // One element for each multipart or enclosed message that is open at once.
    let mut open = [Open::default(); 4];

    let mut copy = [0; MESSAGE.len()];
    let mut written = 0;
    let mut bodies = [&b""[..]; 2];
    let mut parts = 0;
    let mut tables = 0;
    for event in Reader::new(MESSAGE, limits, &mut open)? {
        let event = event?;
        let raw = event.raw();
        copy[written..written + raw.len()].copy_from_slice(raw);
        written += raw.len();
        match event {
            Event::Field(field) if field.name().eq_ignore_ascii_case(b"content-type") => {
                let csv = ContentType::parse(field.body()).is_ok_and(|kind| kind.is("text", "csv"));
                tables += usize::from(csv);
            }
            Event::Body(body) => {
                bodies[parts] = body;
                parts += 1;
            }
            _ => {}
        }
    }
    assert_eq!(bodies, [&b"Hello."[..], b"a,b\r\n"]);
    assert_eq!(tables, 1);
    assert_eq!(copy, MESSAGE);

    let refusal = Reader::new(MESSAGE, limits, &mut [])?.find_map(Result::err);
    assert_eq!(refusal, Some(MimeError::TooDeep { offset: 71 }));
    Ok(())
}
