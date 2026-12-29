// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The structure rules of RFC 2045, RFC 2046 and RFC 5322.

#![forbid(unsafe_code)]

use thin_rust_mime::{EntityKind, Event, Limits, MimeError, Open, Reader};
use thin_rust_testkit::rng::SplitMix64;

const WIDE: Limits = Limits {
    message: 1 << 16,
    header_line: 998,
    fields: 32,
};

/// Walks a message and writes each event as one line, or the refusal.
fn walk(message: &[u8], limits: Limits, depth: usize) -> Result<String, MimeError> {
    let mut open = vec![Open::default(); depth];
    let mut lines = String::new();
    let mut raw = Vec::new();
    for event in Reader::new(message, limits, &mut open)? {
        let event = event?;
        raw.extend_from_slice(event.raw());
        let (label, bytes) = match event {
            Event::Start(EntityKind::Message) => ("message", &[][..]),
            Event::Start(EntityKind::Part) => ("part", &[][..]),
            Event::Field(field) => ("field", field.name()),
            Event::Separator(_) => ("separator", &[][..]),
            Event::Preamble(bytes) => ("preamble", bytes),
            Event::Delimiter { raw, close: false } => ("delimiter", raw),
            Event::Delimiter { raw, close: true } => ("close", raw),
            Event::Body(bytes) => ("body", bytes),
            Event::Epilogue(bytes) => ("epilogue", bytes),
            Event::End { complete: true } => ("end", &[][..]),
            Event::End { complete: false } => ("cut", &[][..]),
        };
        lines.push_str(label);
        if !bytes.is_empty() {
            lines.push(' ');
            lines.push_str(&bytes.escape_ascii().to_string());
        }
        lines.push('\n');
    }
    assert_eq!(raw, message, "the events hold every byte once, in order");
    Ok(lines)
}

fn try_events(message: &str) -> Result<String, MimeError> {
    walk(message.replace('\n', "\r\n").as_bytes(), WIDE, 8)
}

fn events(message: &str) -> String {
    match try_events(message) {
        Ok(seen) => seen,
        Err(refusal) => unreachable!("{refusal}: {message:?}"),
    }
}

fn refusal(message: &str) -> MimeError {
    match try_events(message) {
        Ok(seen) => unreachable!("accepted {message:?} as {seen}"),
        Err(refusal) => refusal,
    }
}

#[test]
fn published_multipart_example_gives_its_two_parts() {
    // RFC 2046, section 5.1.1: the first part does not end with a line break
    // and the second one does.
    let message = "\
Subject: Sample message
Content-type: multipart/mixed; boundary=\"simple boundary\"

Preamble.

--simple boundary

Implicit.
--simple boundary
Content-type: text/plain; charset=us-ascii

Explicit.

--simple boundary--

Epilogue.
";
    assert_eq!(
        events(message),
        r"message
field Subject
field Content-type
separator
preamble Preamble.\r\n
delimiter \r\n--simple boundary\r\n
part
separator
body Implicit.
end
delimiter \r\n--simple boundary\r\n
part
field Content-type
separator
body Explicit.\r\n
end
close \r\n--simple boundary--
epilogue \r\n\r\nEpilogue.\r\n
end
"
    );
}

#[test]
fn message_without_parts_is_one_body() {
    assert_eq!(
        events("A: b\n\n--x\nbody"),
        "message\nfield A\nseparator\nbody --x\\r\\nbody\nend\n"
    );
    assert_eq!(events("A: b\n"), "message\nfield A\nend\n");
    assert_eq!(events(""), "message\nend\n");
    assert_eq!(events("\n"), "message\nseparator\nbody\nend\n");
}

#[test]
fn outer_delimiter_ends_every_entity_inside_it() {
    // RFC 2046, section 5.1.2: the inner multipart and the message lost their end.
    let message = "\
Content-Type: multipart/mixed; boundary=out

--out
Content-Type: message/rfc822

Content-Type: multipart/mixed; boundary=in

--in

a
--out

b
--out--";
    assert_eq!(
        events(message),
        r"message
field Content-Type
separator
delimiter --out\r\n
part
field Content-Type
separator
message
field Content-Type
separator
delimiter --in\r\n
part
separator
body a
end
cut
end
delimiter \r\n--out\r\n
part
separator
body b
end
close \r\n--out--
end
"
    );
}

#[test]
fn longest_open_boundary_counts() {
    // The outer boundary is a prefix of the inner one.
    let message = "\
Content-Type: multipart/mixed; boundary=b

--b
Content-Type: multipart/mixed; boundary=bc

--bc

x
--bc--
--b--";
    let seen = events(message);
    assert!(seen.contains("body x\nend\nclose \\r\\n--bc--\nend\nclose \\r\\n--b--\nend\n"));
}

#[test]
fn delimiter_line_may_have_padding_and_other_text_after_the_boundary() {
    let head = "Content-Type: multipart/mixed; boundary=b\n\n";
    for line in ["--b", "--b \t", "--bx"] {
        let seen = events(&format!("{head}{line}\n\nx\n--b--"));
        assert!(
            seen.contains("separator\nbody x\nend\nclose"),
            "{line}: {seen}"
        );
    }
    // A boundary in the middle of a line, or after a bare LF, is content.
    let seen = walk(
        b"Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\n\r\nx--b\n--b\r\n--b--",
        WIDE,
        1,
    );
    assert!(seen.unwrap().contains("body x--b\\n--b\nend\nclose"));
}

#[test]
fn part_may_end_in_its_header_section() {
    let message = "\
Content-Type: multipart/mixed; boundary=b

--b
--b
A: b
--b

--b--";
    assert_eq!(
        events(message),
        r"message
field Content-Type
separator
delimiter --b\r\n
part
end
delimiter --b\r\n
part
field A
end
delimiter --b\r\n
part
end
close \r\n--b--
end
"
    );
}

#[test]
fn digest_part_without_a_type_is_a_message() {
    let message = "\
Content-Type: multipart/digest; boundary=b

--b

Subject: x

y
--b
Content-Type: text/plain

z
--b--";
    let seen = events(message);
    assert!(
        seen.contains("part\nseparator\nmessage\nfield Subject\nseparator\nbody y\nend\nend\n")
    );
    assert!(seen.contains("part\nfield Content-Type\nseparator\nbody z\nend\n"));
}

#[test]
fn entity_with_an_invalid_type_is_read_as_text() {
    // RFC 2045, section 5.2. The colon needs quotes.
    assert_eq!(
        events("Content-Type: multipart/mixed; boundary=a:b\n\n--a:b"),
        "message\nfield Content-Type\nseparator\nbody --a:b\nend\n"
    );
}

#[test]
fn quoted_folded_boundary_is_compared_by_its_value() {
    let seen =
        events("content-TYPE: MULTIPART/x (c);\n Boundary=\"a\\b\n c\"\n\n--ab c\n\nx\n--ab c--");
    assert!(seen.contains("body x\nend\nclose \\r\\n--ab c--\nend\n"));
}

#[test]
fn field_keeps_its_folds_and_obsolete_white_space() {
    let message = b"Subject \t: a\r\n b\r\n\r\n";
    let mut open = [];
    let mut reader = Reader::new(message, WIDE, &mut open).unwrap();
    assert_eq!(reader.next(), Some(Ok(Event::Start(EntityKind::Message))));
    let Some(Ok(Event::Field(field))) = reader.next() else {
        unreachable!("the message begins with a field")
    };
    assert_eq!(field.name(), b"Subject");
    assert_eq!(field.body(), b" a\r\n b");
    assert_eq!(field.raw()[field.body_offset()..], b" a\r\n b\r\n"[..]);
    assert_eq!(reader.offset(), field.raw().len());
}

#[test]
fn malformed_header_section_is_refused_at_its_offset() {
    assert_eq!(
        refusal("A: b\nno colon\n"),
        MimeError::InvalidField { offset: 9 }
    );
    assert_eq!(refusal(": b\n"), MimeError::InvalidField { offset: 0 });
    assert_eq!(refusal(" b\n"), MimeError::InvalidField { offset: 0 });
    for line in ["A", "A\x7f: b\n", "A\u{e9}: b\n"] {
        assert_eq!(refusal(line), MimeError::InvalidField { offset: 1 });
    }
    assert_eq!(refusal("A: b"), MimeError::UnterminatedField { offset: 4 });
}

#[test]
fn ambiguous_structure_is_refused_at_the_field() {
    let kind = "Content-Type: multipart/mixed; boundary=b\n";
    assert_eq!(
        refusal(&format!("{kind}content-type: text/plain\n\n")),
        MimeError::DuplicateField { offset: 43 }
    );
    assert_eq!(
        refusal("Content-Transfer-Encoding: 7bit\nContent-Transfer-Encoding: 8bit\n\n"),
        MimeError::DuplicateField { offset: 33 }
    );
    let invalid = MimeError::InvalidBoundary { offset: 6 };
    for parameters in [
        "",
        "; boundary=\"\"",
        "; boundary=\"b \"",
        "; boundary=\"b*\"",
        "; boundary=\"b;\"",
        "; boundary=\"b&\"",
        "; boundary=a; boundary=b",
    ] {
        let message = format!("A: b\nContent-Type: multipart/mixed{parameters}\n\n");
        assert_eq!(refusal(&message), invalid, "{parameters}");
    }
    for (kind, content, inner) in [
        (kind, "--b\n\nx\n--b--", "\npart\n"),
        ("Content-Type: message/rfc822\n", "A: b\n\nx", "\nmessage\n"),
    ] {
        for name in ["base64", "Quoted-Printable"] {
            assert_eq!(
                refusal(&format!("Content-Transfer-Encoding: {name}\n{kind}\n")),
                MimeError::EncodedComposite { offset: 0 }
            );
        }
        for name in ["7bit", "8BIT (x)", "binary"] {
            let message = format!("Content-Transfer-Encoding: {name}\n{kind}\n{content}");
            assert!(events(&message).contains(inner), "{name}");
        }
    }
}

#[test]
fn unrecognized_encoding_makes_the_content_opaque() {
    // RFC 2045, section 6.4, for a field that names no encoding known here.
    for name in ["x-foo", "two words", ""] {
        for kind in ["multipart/mixed; boundary=b", "message/rfc822"] {
            let message = format!("Content-Type: {kind}\nContent-Transfer-Encoding: {name}\n\n--b");
            assert!(events(&message).ends_with("separator\nbody --b\nend\n"));
        }
    }
}

#[test]
fn boundary_of_an_open_multipart_cannot_be_used_again() {
    let kind = "Content-Type: multipart/mixed; boundary=b\n";
    let inner = MimeError::InvalidBoundary { offset: 50 };
    // With and without a preamble, and without an empty line.
    for rest in ["\n--b\n\nx\n--b--\n--b--", "\n\n--b\n\nx", ""] {
        assert_eq!(
            refusal(&format!("{kind}\n--b\n{kind}{rest}")),
            inner,
            "{rest}"
        );
    }
    // An enclosed message between the two, and the same boundary with a quoted byte.
    let quoted = "Content-Type: multipart/mixed; boundary=\"\\b\"\n";
    assert_eq!(
        refusal(&format!(
            "{kind}\n--b\nContent-Type: message/rfc822\n\n{quoted}\n"
        )),
        MimeError::InvalidBoundary { offset: 82 }
    );
    // Letter case tells two boundaries apart.
    events(&format!("{kind}\n--b\n{}\n", kind.replace("=b", "=B")));
    // A sibling may use the boundary of a multipart that has ended.
    let part = "--o\nContent-Type: multipart/mixed; boundary=i\n\n--i\n\nx\n--i--\n";
    let outer = "Content-Type: multipart/mixed; boundary=o\n\n";
    events(&format!("{outer}{part}{part}--o--"));
}

#[test]
fn outer_boundary_that_extends_the_inner_one_ends_the_inner_multipart() {
    let message = "\
Content-Type: multipart/mixed; boundary=bc

--bc
Content-Type: multipart/mixed; boundary=b

--bc

x
--bc--";
    let seen = events(message);
    assert!(seen.contains("cut\ndelimiter \\r\\n--bc\\r\\n\npart\nseparator\nbody x"));
}

#[test]
fn only_an_enclosed_rfc822_message_is_read_into() {
    assert_eq!(
        events("Content-Type: message/partial\n\nA: b"),
        "message\nfield Content-Type\nseparator\nbody A: b\nend\n"
    );
    let seen = events(
        "Content-Type: multipart/digest; boundary=b\n\n--b\nContent-Type: bad\n\nA: b\n--b--",
    );
    assert!(seen.contains("separator\nbody A: b\nend\nclose"));
}

#[test]
fn multipart_without_an_empty_line_is_cut() {
    assert!(events("Content-Type: multipart/mixed; boundary=b\n").ends_with("cut\n"));
}

#[test]
fn tab_folds_a_field_and_an_unfinished_line_has_the_same_limit() {
    assert_eq!(events("A: b\n\tc\n"), "message\nfield A\nend\n");
    let limits = Limits {
        header_line: 4,
        ..WIDE
    };
    assert_eq!(
        walk(b"A: bc", limits, 0),
        Err(MimeError::LineTooLong { offset: 4 })
    );
}

#[test]
fn boundary_holds_at_most_70_characters() {
    let message = |len| {
        format!(
            "Content-Type: multipart/x; boundary={}\n\n",
            "b".repeat(len)
        )
    };
    assert!(events(&message(70)).ends_with("cut\n"));
    let punctuation = "Content-Type: multipart/x; boundary=\"'()+_,-./:=? b\"\n\n";
    assert!(events(punctuation).ends_with("cut\n"));
    assert_eq!(
        refusal(&message(71)),
        MimeError::InvalidBoundary { offset: 0 }
    );
}

#[test]
fn each_limit_refuses_the_first_input_beyond_it() {
    let message = b"A: b\r\nLonger: cd\r\n ef\r\n\r\nx";
    let exact = Limits {
        message: message.len(),
        header_line: 10,
        fields: 2,
    };
    assert!(walk(message, exact, 0).is_ok());
    assert_eq!(
        walk(
            message,
            Limits {
                message: 25,
                ..exact
            },
            0
        ),
        Err(MimeError::MessageTooLong {
            length: 26,
            limit: 25
        })
    );
    assert_eq!(
        walk(
            message,
            Limits {
                header_line: 9,
                ..exact
            },
            0
        ),
        Err(MimeError::LineTooLong { offset: 15 })
    );
    assert_eq!(
        walk(message, Limits { fields: 1, ..exact }, 0),
        Err(MimeError::TooManyFields { offset: 6 })
    );
    // An enclosed message in a multipart takes two elements of the storage.
    let nested = b"Content-Type: multipart/digest; boundary=b\r\n\r\n--b\r\n\r\n\r\nx";
    assert!(walk(nested, WIDE, 2).is_ok());
    assert_eq!(
        walk(nested, WIDE, 1),
        Err(MimeError::TooDeep { offset: 53 })
    );
    assert_eq!(
        walk(nested, WIDE, 0),
        Err(MimeError::TooDeep { offset: 46 })
    );
}

#[test]
fn reader_ends_after_a_refusal() {
    let mut open = [];
    let mut reader = Reader::new(b"bad\r\n", WIDE, &mut open).unwrap();
    assert!(reader.by_ref().any(|event| event.is_err()));
    assert_eq!(reader.next(), None);
}

#[test]
fn accepted_messages_are_balanced_and_hold_every_byte() {
    const PIECES: [&str; 16] = [
        "\r\n",
        "\r\n",
        "\r\n",
        "--a",
        "--b",
        "--ab",
        "--",
        "\n",
        "\r",
        " ",
        "x",
        "A: b\r\n",
        "Content-Type: multipart/mixed; boundary=a\r\n\r\n",
        "Content-Type: multipart/digest; boundary=ab\r\n\r\n",
        "Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\n",
        "Content-Type: message/rfc822\r\n\r\n",
    ];
    let mut rng = SplitMix64::new(176);
    let mut accepted = 0;
    for _ in 0..4000 {
        let mut message = String::new();
        for _ in 0..rng.next_u64() % 14 {
            message.push_str(PIECES[(rng.next_u64() % 16) as usize]);
        }
        // `walk` checks that the events hold every byte.
        if let Ok(seen) = walk(message.as_bytes(), WIDE, 16) {
            accepted += 1;
            let count = |names: [&str; 2]| seen.lines().filter(|line| names.contains(line)).count();
            assert_eq!(
                count(["message", "part"]),
                count(["end", "cut"]),
                "{message:?}"
            );
        }
    }
    assert!(accepted > 1000, "{accepted} messages were accepted");
}
