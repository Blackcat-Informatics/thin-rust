// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stops at the header and the end of each gzip member, and the limits on
//! the optional header fields (RFC 1952 §2.3), with the input divided at each
//! of its bytes.

use crate::support::{SetLimit, member};
use thin_rust_crc32::Crc32;
use thin_rust_deflate::{
    Error, ErrorKind, FeedError, GzipDecoder, Inflater, Level, MemberHeader, MemberStatus, Status,
    deflate, gzip,
};

/// The optional parts of a header. An absent field is `None`.
#[derive(Clone, Copy, Default)]
struct Parts<'a> {
    time: [u8; 4],
    extra: Option<&'a [u8]>,
    name: Option<&'a [u8]>,
    comment: Option<&'a [u8]>,
    checksum: bool,
}

/// A member of `payload` under the header of `parts`, and the length of that
/// header.
fn framed(parts: Parts<'_>, payload: &[u8]) -> (Vec<u8>, usize) {
    let flags = u8::from(parts.checksum) << 1
        | u8::from(parts.extra.is_some()) << 2
        | u8::from(parts.name.is_some()) << 3
        | u8::from(parts.comment.is_some()) << 4;
    let rest = member(flags, &deflate::compress(payload, Level::DEFAULT), payload);
    let mut out = rest[..10].to_vec();
    out[4..8].copy_from_slice(&parts.time);
    if let Some(extra) = parts.extra {
        let Ok(length) = u16::try_from(extra.len()) else {
            unreachable!("a short field")
        };
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(extra);
    }
    for text in [parts.name, parts.comment].into_iter().flatten() {
        out.extend_from_slice(text);
        out.push(0);
    }
    if parts.checksum {
        let [low, high, ..] = Crc32::checksum(&out).to_le_bytes();
        out.extend_from_slice(&[low, high]);
    }
    let length = out.len();
    out.extend_from_slice(&rest[10..]);
    (out, length)
}

/// A stop: the four facts of a header or `None` at the end of a member, the
/// input taken and the output given until then.
type Stop = (Option<[bool; 4]>, usize, usize);

fn facts(header: MemberHeader) -> [bool; 4] {
    [
        header.has_modification_time(),
        header.has_extra(),
        header.has_name(),
        header.has_comment(),
    ]
}

/// Reads `file` in two parts, divided at `cut`, through a small slice. Returns
/// the stops before the end or the refusal, and the output.
fn walk(decoder: &mut GzipDecoder, file: &[u8], cut: usize) -> (Vec<Stop>, Result<Vec<u8>, Error>) {
    let (mut stops, mut out, mut room, mut taken) = (Vec::new(), Vec::new(), [0; 3], 0);
    for end in [cut, file.len()] {
        loop {
            let progress = match decoder.feed_member(&file[taken..end], &mut room) {
                Ok(progress) => progress,
                Err(error) => return (stops, Err(error)),
            };
            taken += progress.consumed;
            out.extend_from_slice(&room[..progress.written]);
            match progress.status {
                MemberStatus::Header(header) => {
                    stops.push((Some(facts(header)), taken, out.len()));
                }
                MemberStatus::End => stops.push((None, taken, out.len())),
                MemberStatus::OutputFull => {}
                MemberStatus::NeedsInput => break,
            }
        }
        assert_eq!(taken, end);
    }
    (stops, decoder.finish().map(|()| out))
}

/// Every combination of the optional parts is reported when the header ends
/// and before any content, and the end of the member with the input it took.
#[test]
fn each_member_stops_after_its_header_and_after_its_trailer() {
    let mut decoder = GzipDecoder::new();
    for bits in 0..64_u8 {
        let has = |bit: u8| bits >> bit & 1 == 1;
        // A field without content is present as well.
        let field = |bit, text| has(bit).then_some(if has(5) { text } else { b"".as_slice() });
        let parts = Parts {
            // The last byte alone is a time other than zero.
            time: [0, 0, 0, u8::from(has(0))],
            extra: field(1, b"XY\x01\0\0"),
            name: field(2, b"name"),
            comment: field(3, b"a comment"),
            checksum: has(4),
        };
        let (first, header) = framed(parts, b"content");
        let (second, _) = framed(Parts::default(), b"next");
        let file = [first.as_slice(), &second].concat();
        let end = first.len();
        let expected = [
            (Some([has(0), has(1), has(2), has(3)]), header, 0),
            (None, end, 7),
            (Some([false; 4]), end + 10, 7),
            (None, file.len(), 11),
        ];
        for cut in 0..=file.len() {
            decoder.reset();
            let (stops, out) = walk(&mut decoder, &file, cut);
            assert_eq!(stops, expected, "{bits:#b}, cut at {cut}");
            assert_eq!(out.as_deref(), Ok(b"contentnext".as_slice()));
        }
    }
}

/// The caller owns what follows a stop: it can leave it, or go on over all
/// later members in one call.
#[test]
fn the_caller_decides_what_follows_a_stop() {
    let one = gzip::compress(b"one", Level::DEFAULT);
    let file = [
        one.as_slice(),
        &gzip::compress(b"two", Level::DEFAULT),
        &one,
    ]
    .concat();
    // Zero to six stops, and then the rest at once.
    for stops in 0..=6 {
        let (mut decoder, mut out, mut taken) = (GzipDecoder::new(), Vec::new(), 0);
        for _ in 0..stops {
            let progress = decoder.feed_member_to_vec(&file[taken..], &mut out);
            taken += progress.map_or(0, |progress| progress.consumed);
        }
        assert_eq!(decoder.members(), stops / 2);
        let rest = decoder.feed_to_vec(&file[taken..], &mut out);
        assert_eq!(rest.map(|rest| taken + rest.consumed), Ok(file.len()));
        assert_eq!(
            (decoder.finish(), out.as_slice()),
            (Ok(()), b"onetwoone".as_slice())
        );
    }

    // Bytes that are no member are refused only once they are fed.
    let mut decoder = GzipDecoder::new();
    let mut out = Vec::new();
    let followed = [one.as_slice(), b"other data"].concat();
    let header = decoder.feed_member_to_vec(&followed, &mut out);
    assert_eq!(header.map(|header| header.consumed), Ok(10));
    // The header without its content is no whole file.
    let truncated = decoder.finish().map_err(|error| error.kind());
    assert_eq!(truncated, Err(ErrorKind::Truncated));
    let end = decoder.feed_member_to_vec(&followed[10..], &mut out);
    assert_eq!(end.map(|end| end.consumed), Ok(one.len() - 10));
    assert_eq!(
        (decoder.finish(), out.as_slice()),
        (Ok(()), b"one".as_slice())
    );
    let refused = decoder.feed_member_to_vec(&followed[one.len()..], &mut out);
    let refused = refused.map_err(|error| (error.kind(), error.offset()));
    assert_eq!(refused, Err((ErrorKind::TrailingGarbage, one.len() as u64)));
}

/// How to limit a field, the refusal, the length of the field, its offset, and
/// the bytes from there that decide.
type Limited = (SetLimit, fn(u64) -> ErrorKind, u64, usize, usize);

/// Each field has a limit of its own. A length at the limit is accepted, and
/// the refusal needs no byte beyond the one that passes the limit.
#[test]
fn a_header_field_longer_than_its_limit_is_refused() {
    let parts = Parts {
        extra: Some(b"extra"),
        name: Some(b"a name"),
        comment: Some(b"comment"),
        checksum: true,
        ..Parts::default()
    };
    let (file, _) = framed(parts, b"content");
    let limits: [Limited; 3] = [
        (
            GzipDecoder::set_extra_limit,
            |limit| ErrorKind::ExtraLimitExceeded { limit },
            5,
            10,
            2,
        ),
        (
            GzipDecoder::set_name_limit,
            |limit| ErrorKind::NameLimitExceeded { limit },
            6,
            17,
            6,
        ),
        (
            GzipDecoder::set_comment_limit,
            |limit| ErrorKind::CommentLimitExceeded { limit },
            7,
            24,
            7,
        ),
    ];
    for (set, kind, length, offset, decides) in limits {
        let (mut exact, mut below) = (GzipDecoder::new(), GzipDecoder::new());
        set(&mut exact, length);
        set(&mut below, length - 1);
        let refused = |error: Error| (error.kind(), error.offset());
        let expected = Err((kind(length - 1), offset as u64));
        for cut in 0..=file.len() {
            // A reset keeps the limit.
            exact.reset();
            below.reset();
            let (_, out) = walk(&mut exact, &file, cut);
            assert_eq!(out.as_deref(), Ok(b"content".as_slice()));
            let (stops, out) = walk(&mut below, &file, cut);
            assert_eq!(
                (stops, out.map_err(refused)),
                (Vec::new(), expected.clone())
            );
        }
        let mut out = Vec::new();
        below.reset();
        let before = below.feed_to_vec(&file[..offset + decides - 1], &mut out);
        assert!(before.is_ok());
        let passes = below.feed_to_vec(&file[offset + decides - 1..][..1], &mut out);
        assert_eq!(passes.map(|_| Vec::new()).map_err(refused), expected);
    }
}

/// A header is reported only once its checksum was found right.
#[test]
fn a_header_with_a_wrong_checksum_is_not_reported() {
    let parts = Parts {
        name: Some(b"name"),
        checksum: true,
        ..Parts::default()
    };
    let (mut file, header) = framed(parts, b"content");
    let computed = u16::from_le_bytes([file[header - 2], file[header - 1]]);
    file[header - 1] ^= 1;
    let stored = computed ^ 0x100;
    let kind = ErrorKind::HeaderCrcMismatch { stored, computed };
    for cut in 0..=file.len() {
        let (stops, out) = walk(&mut GzipDecoder::new(), &file, cut);
        let refused = out.map_err(|error| (error.kind(), error.offset()));
        assert_eq!(
            (stops, refused),
            (Vec::new(), Err((kind, header as u64 - 2)))
        );
    }
}

/// Refuse the second window of a single call. The first window stays
/// delivered and the second enters the checksum exactly once, on retry.
#[test]
fn resume_after_an_accepted_prefix() {
    let text = b"header,data\r\n".repeat(13_000);
    let file = gzip::compress(&text, Level::DEFAULT);
    let mut decoder = GzipDecoder::new();
    decoder.set_limit(text.len() as u64);
    let header = decoder
        .try_feed_member_with(&file, |_| Err(()))
        .expect("the header precedes every byte of output");
    let mut input = &file[header.consumed..];
    let mut seen = 0;
    let Err(FeedError::Sink {
        error: 42,
        consumed,
        accepted,
    }) = decoder.try_feed_member_with(input, |bytes| {
        if seen != 0 {
            return Err(42);
        }
        seen = bytes.len();
        assert_eq!(bytes, &text[..seen]);
        Ok(())
    })
    else {
        unreachable!("second window refused")
    };
    assert_eq!(accepted, seen);
    assert!(seen > 0 && seen < text.len());
    assert_eq!(decoder.total_out(), seen as u64);
    input = &input[consumed..];
    let mut out = Vec::new();
    let end = decoder.feed_member_to_vec(input, &mut out).unwrap();
    assert_eq!(end.status, MemberStatus::End);
    assert_eq!(end.consumed, input.len());
    assert_eq!(out, &text[seen..]);
    assert_eq!(decoder.finish(), Ok(()));

    let raw = deflate::compress(&text, Level::DEFAULT);
    let mut inflater = Inflater::new();
    let mut output = Vec::new();
    let Err(FeedError::Sink {
        error: (),
        consumed,
        accepted,
    }) = inflater.try_feed_with(&raw, |bytes| {
        if !output.is_empty() {
            return Err(());
        }
        output.extend_from_slice(bytes);
        Ok(())
    })
    else {
        unreachable!("second window refused")
    };
    assert_eq!(accepted, output.len());
    let end = inflater.feed_to_vec(&raw[consumed..], &mut output).unwrap();
    assert_eq!(end.status, Status::StreamEnd);
    assert_eq!(output, text);
}

#[test]
fn reusable_output_limits_and_decode_errors_cover_all_members() {
    let mut file = gzip::compress(b"one", Level::DEFAULT);
    file.extend(gzip::compress(b"two", Level::DEFAULT));
    let mut out = Vec::with_capacity(7);
    out.push(b'!');
    let capacity = out.capacity();
    gzip::decompress_into(&file, &mut out, 6).unwrap();
    assert_eq!(&out, b"!onetwo");
    assert_eq!(out.capacity(), capacity);
    out.truncate(1);
    assert_eq!(
        gzip::decompress_into(&file, &mut out, 5)
            .unwrap_err()
            .kind(),
        ErrorKind::LimitExceeded { limit: 5 }
    );
    assert!(out.starts_with(b"!one"));
    let at = file.len() - 8;
    file[at] ^= 1;
    let mut decoder = GzipDecoder::new();
    let mut input = &file[..];
    let error = loop {
        match decoder.try_feed_member_with(input, |_| Ok::<_, ()>(())) {
            Ok(p) => {
                assert!(p.consumed > 0);
                input = &input[p.consumed..];
            }
            Err(error) => break error,
        }
    };
    out.truncate(1);
    let fault = gzip::decompress_into(&file, &mut out, 6).unwrap_err();
    assert_eq!(fault.offset(), at as u64);
    assert_eq!(out, b"!onetwo");
    assert_eq!(error, FeedError::Decode(fault));
    assert_eq!(decoder.finish(), Err(fault));
}
