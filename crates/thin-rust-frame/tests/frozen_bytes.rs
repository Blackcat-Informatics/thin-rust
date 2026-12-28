// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The bytes of both frames, which stored identities depend on.
//!
//! Every expected value is written out. The framing module of `PurRDF` at the
//! revision that the inventory of this crate names gives the same bytes.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use thin_rust_frame::{
    Domain, FrameError, frame_be_labelled_into, frame_be_labelled_len, frame_be_labelled_parts,
    frame_be_labelled_with, frame_le_display_into, frame_le_display_with, frame_le_into,
    frame_le_parts, frame_le_with, prefix, try_frame_be_labelled_with, try_frame_le_with,
};

/// The little-endian frame of `field` from every form that takes a sink. The
/// forms agree, also through a sink behind a pointer.
fn little(field: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    frame_le_with(field, &mut |part| out.extend_from_slice(part));
    assert_eq!(thin_rust_frame::frame_le_len(field.len()), Some(out.len()));
    let mut fallible = Vec::new();
    let taken = try_frame_le_with(field, |part| {
        fallible.extend_from_slice(part);
        Ok::<(), ()>(())
    });
    assert_eq!((taken, &fallible), (Ok(()), &out));
    let mut erased = Vec::new();
    let mut sink: &mut dyn FnMut(&[u8]) = &mut |part| erased.extend_from_slice(part);
    frame_le_with(field, &mut sink);
    assert_eq!(erased, out);
    #[cfg(feature = "std")]
    {
        let mut appended = vec![0xa5];
        thin_rust_frame::frame_le(&mut appended, field);
        assert_eq!(appended[0], 0xa5, "the earlier bytes stay");
        assert_eq!(appended[1..], out);
    }
    out
}

/// The labelled frame of `label` and `value` from every form.
fn labelled(label: &str, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    frame_be_labelled_with(label, value, &mut |part| out.extend_from_slice(part));
    assert_eq!(frame_be_labelled_len(label, value), Some(out.len()));
    #[cfg(feature = "std")]
    {
        let mut appended = vec![0xa5];
        thin_rust_frame::frame_be_labelled(&mut appended, label, value);
        assert_eq!(appended[0], 0xa5, "the earlier bytes stay");
        assert_eq!(appended[1..], out);
    }
    out
}

#[test]
fn a_field_follows_its_little_endian_length() {
    assert_eq!(little(b""), [0; 8]);
    assert_eq!(little(b"\0"), [1, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(little(b"abc"), *b"\x03\0\0\0\0\0\0\0abc");
    assert_eq!(
        little("\u{10ffff}".as_bytes()),
        *b"\x04\0\0\0\0\0\0\0\xf4\x8f\xbf\xbf"
    );
}

/// Each length stands beside a carry out of the first or second byte.
#[test]
fn a_length_carries_into_its_next_byte() {
    for (len, expected) in [
        (255, [0xff, 0, 0, 0, 0, 0, 0, 0]),
        (256, [0, 1, 0, 0, 0, 0, 0, 0]),
        (257, [1, 1, 0, 0, 0, 0, 0, 0]),
        (65_535, [0xff, 0xff, 0, 0, 0, 0, 0, 0]),
        (65_536, [0, 0, 1, 0, 0, 0, 0, 0]),
    ] {
        let field = vec![0x5a; len];
        let frame = little(&field);
        assert_eq!(frame[..8], expected);
        assert_eq!(frame[8..], field);
        let mut reversed = expected;
        reversed.reverse();
        let frame = labelled("", &field);
        assert_eq!(frame[..8], [0; 8]);
        assert_eq!(frame[8..16], reversed);
        assert_eq!(frame[16..], field);
    }
    assert_eq!(prefix(0x0403_0201), [1, 2, 3, 4, 0, 0, 0, 0]);
}

#[test]
fn a_label_and_a_value_follow_their_big_endian_lengths() {
    assert_eq!(labelled("", b""), [0; 16]);
    assert_eq!(
        labelled("k", b"vv"),
        *b"\0\0\0\0\0\0\0\x01k\0\0\0\0\0\0\0\x02vv"
    );
    let long = labelled("ab", &[0xff; 0x0102]);
    assert_eq!(long[..18], *b"\0\0\0\0\0\0\0\x02ab\0\0\0\0\0\0\x01\x02");
    assert_eq!(long[18..], [0xff; 0x0102]);
}

/// Every list of up to three of these fields has its own bytes. Among them are
/// lists that differ only in the place of a boundary, and fields that hold the
/// frame of another field.
#[test]
fn different_lists_of_fields_give_different_bytes() {
    let framed_a = little(b"a");
    let fields: [&[u8]; 8] = [b"", b"a", b"b", b"ab", b"ba", &[0; 8], &framed_a, b"\x01"];
    let mut lists: Vec<Vec<&[u8]>> = vec![Vec::new()];
    let mut start = 0;
    for _ in 0..3 {
        let end = lists.len();
        for at in start..end {
            for field in fields {
                let mut longer = lists[at].clone();
                longer.push(field);
                lists.push(longer);
            }
        }
        start = end;
    }
    assert_eq!(lists.len(), 1 + 8 + 64 + 512);
    let mut seen = BTreeMap::new();
    for list in &lists {
        let bytes: Vec<u8> = list.iter().flat_map(|field| little(field)).collect();
        if let Some(other) = seen.insert(bytes, list) {
            panic!("{list:?} and {other:?} have one frame");
        }
    }
    assert_ne!(labelled("ab", b"c"), labelled("a", b"bc"));
}

/// A refusal of the length keeps the field from the sink.
#[test]
fn no_part_follows_a_refusal() {
    let mut calls = 0;
    let refused = try_frame_le_with(b"ab", |_| {
        calls += 1;
        Err::<(), _>("full")
    });
    assert_eq!((refused, calls), (Err("full"), 1));
    for stop in 0..4 {
        let mut accepted = Vec::new();
        let mut calls = 0;
        let refused = try_frame_be_labelled_with("é", b"v", |part| {
            calls += 1;
            if calls == stop + 1 {
                return Err(stop);
            }
            accepted.extend_from_slice(part);
            Ok(())
        });
        assert_eq!((refused, calls), (Err(stop), stop + 1));
        assert_eq!(accepted, labelled("é", b"v")[..[0, 8, 10, 18][stop]]);
    }
}

/// The scatter/gather form borrows the fields, including an empty field,
/// and hands all pieces to the destination in one call.
#[test]
fn all_pieces_reach_the_sink_together_in_wire_order() {
    let field = [0x5a; 256];
    let label = "é";
    let mut calls = 0;
    let little_parts = frame_le_parts(&field, |parts| {
        calls += 1;
        assert!(core::ptr::eq(parts[1], field.as_slice()));
        parts.concat()
    });
    assert_eq!(little_parts, little(&field));
    let labelled_parts = frame_be_labelled_parts(label, &field, |parts| {
        calls += 1;
        assert!(core::ptr::eq(parts[1], label.as_bytes()));
        assert!(core::ptr::eq(parts[3], field.as_slice()));
        parts.concat()
    });
    assert_eq!(labelled_parts, labelled(label, &field));
    assert_eq!(calls, 2);
    assert_eq!(
        frame_be_labelled_parts("", &[], |parts| parts.concat()),
        [0; 16]
    );
}

/// A known length gets an all-or-nothing write even if the prefix fits.
#[test]
fn slices_admit_only_complete_frames() {
    let mut out = [0x5a; 20];
    assert_eq!(
        frame_le_into(&mut out[..8], b"x"),
        Err(FrameError::OutputTooShort {
            needed: 9,
            available: 8
        })
    );
    assert_eq!(
        frame_be_labelled_into(&mut out[..18], "é", b"x"),
        Err(FrameError::OutputTooShort {
            needed: 19,
            available: 18
        })
    );
    assert_eq!(out, [0x5a; 20]);
    assert_eq!(
        frame_le_into(&mut out[..8], b"").expect("prefix fits"),
        &[0; 8]
    );
    assert_eq!(
        frame_be_labelled_into(&mut out, "é", b"x").expect("fits"),
        labelled("é", b"x")
    );
    assert_eq!(out[19], 0x5a);
    assert_eq!(prefix(usize::MAX), (usize::MAX as u64).to_le_bytes());
}

/// Text that arrives in pieces, with a scalar of four bytes and a NUL.
struct Pieces;

impl std::fmt::Display for Pieces {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("-123")?;
        out.write_str("\u{1f408}")?;
        out.write_str("\0x")
    }
}

#[test]
fn rendered_text_has_the_frame_of_its_bytes() {
    let mut out = Vec::new();
    frame_le_display_with(10, &Pieces, &mut |part| out.extend_from_slice(part))
        .expect("the text has ten bytes");
    assert_eq!(out, *b"\x0a\0\0\0\0\0\0\0-123\xf0\x9f\x90\x88\0x");
    let mut storage = [0xff; 19];
    assert_eq!(
        frame_le_display_into(&mut storage, &Pieces).expect("fits"),
        out
    );
    assert_eq!(storage[18], 0xff);
    #[cfg(feature = "std")]
    {
        let mut appended = vec![0xa5];
        thin_rust_frame::frame_le_display(&mut appended, &Pieces).expect("fits");
        assert_eq!(appended[0], 0xa5);
        assert_eq!(appended[1..], out);
    }
}

/// A failed write leaves no new length in the slice. A vector can
/// withdraw the entire field, including bytes already formatted.
#[test]
fn failed_formatting_never_publishes_a_new_prefix() {
    struct Fails(core::cell::Cell<usize>);
    impl std::fmt::Display for Fails {
        fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            self.0.set(self.0.get() + 1);
            out.write_str("é")?;
            Err(std::fmt::Error)
        }
    }
    let value = Fails(core::cell::Cell::new(0));
    let mut out = [0x5a; 12];
    assert_eq!(
        frame_le_display_into(&mut out[..7], &value),
        Err(FrameError::OutputTooShort {
            needed: 8,
            available: 7
        })
    );
    assert_eq!(value.0.get(), 0);
    assert_eq!(
        frame_le_display_into(&mut out, &Pieces),
        Err(FrameError::OutputTooShort {
            needed: 16,
            available: 12
        })
    );
    assert_eq!(out[..8], [0x5a; 8]);
    assert_eq!(&out[8..], b"-123");
    assert_eq!(
        frame_le_display_into(&mut out, &value),
        Err(FrameError::Format)
    );
    assert_eq!(value.0.get(), 1);
    assert_eq!(out[..8], [0x5a; 8]);
    #[cfg(feature = "std")]
    {
        let mut earlier = b"prior".to_vec();
        assert_eq!(
            thin_rust_frame::frame_le_display(&mut earlier, &value),
            Err(thin_rust_frame::AppendError::Format)
        );
        assert_eq!(value.0.get(), 2);
        assert_eq!(earlier, b"prior");
    }
}

/// A text one byte shorter or longer than stated is refused, and the sink
/// never takes more text than the length states.
#[test]
fn rendered_text_of_another_length_is_refused() {
    for wrong in [9, 11] {
        let mut taken = 0;
        let refused = frame_le_display_with(wrong, &Pieces, &mut |part| taken += part.len());
        assert!(refused.is_err());
        assert!(taken <= 8 + wrong);
    }
}

/// Nothing is added to the bytes of a domain, and control bytes and scalars of
/// more than one byte are text.
#[test]
fn a_domain_keeps_its_bytes() {
    const RECORD: Domain = Domain::new(b"example.org.v1.record\0");
    assert_eq!(RECORD.as_bytes(), b"example.org.v1.record\0");
    assert_eq!(
        Domain::new(b"example/\xc3\xa9\x1f").as_str(),
        "example/\u{e9}\x1f"
    );
}

#[test]
#[should_panic(expected = "a hash domain is UTF-8 text")]
fn a_domain_that_is_no_text_is_refused() {
    let _ = Domain::new(b"example/\xff/v1");
}
