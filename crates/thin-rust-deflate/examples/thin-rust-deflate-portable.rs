// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Pack a message, read it back in small pieces under a limit, stop at the end
//! of a member, and find where a damaged copy goes wrong.

#![forbid(unsafe_code)]

use thin_rust_deflate::{
    Deflater, Error, ErrorKind, FeedError, GzipDecoder, Inflater, Level, MemberStatus, Status,
    common_prefix_len, deflate, gzip, inflate, zlib,
};

/// The decoded bytes, taken in chunks of `chunk` and given in pieces of 64.
fn unpack(framed: &[u8], chunk: usize, limit: u64) -> Result<Vec<u8>, Error> {
    let mut decoder = GzipDecoder::new();
    decoder.set_limit(limit);
    let (mut out, mut room) = (Vec::new(), [0; 64]);
    for mut input in framed.chunks(chunk) {
        loop {
            let progress = decoder.feed(input, &mut room)?;
            out.extend_from_slice(&room[..progress.written]);
            input = &input[progress.consumed..];
            if progress.status == Status::NeedsInput {
                break;
            }
        }
    }
    decoder.finish()?;
    Ok(out)
}

/// The first member of `file` and its length there, if its header has neither a
/// name nor a comment.
fn first_member(file: &[u8]) -> Result<Option<(Vec<u8>, usize)>, Error> {
    let mut decoder = GzipDecoder::new();
    decoder.set_name_limit(8);
    let (mut out, mut taken) = (Vec::new(), 0);
    loop {
        let progress = decoder.feed_member_to_vec(&file[taken..], &mut out)?;
        taken += progress.consumed;
        match progress.status {
            MemberStatus::Header(header) if header.has_name() || header.has_comment() => {
                return Ok(None);
            }
            MemberStatus::Header(_) | MemberStatus::OutputFull => {}
            MemberStatus::NeedsInput => return decoder.finish().map(|()| None),
            MemberStatus::End => return Ok(Some((out, taken))),
        }
    }
}

/// Check a bounded record directly in the window, without staging the output.
/// A refusal leaves the first offered piece for the next call.
fn bounded_record() {
    let text = b"a,b\r\n1,2\r\n";
    let file = gzip::compress(text, Level::DEFAULT);
    assert!(file.len() <= 64);
    let mut decoder = GzipDecoder::new();
    decoder.set_limit(text.len() as u64);
    for split in 0..=file.len() {
        decoder.reset();
        let mut accepted = 0;
        let mut refused = false;
        let mut headers = 0;
        for mut input in [&file[..split], &file[split..]] {
            loop {
                let result = decoder.try_feed_member_with(input, |bytes| {
                    assert_ne!(bytes, []);
                    if !refused {
                        return Err("retry");
                    }
                    let end = accepted + bytes.len();
                    assert_eq!(bytes, &text[accepted..end]);
                    accepted = end;
                    Ok(())
                });
                match result {
                    Err(FeedError::Sink {
                        error: "retry",
                        consumed,
                        accepted: 0,
                    }) if !refused => {
                        refused = true;
                        input = &input[consumed..];
                    }
                    Ok(progress) => {
                        input = &input[progress.consumed..];
                        match progress.status {
                            MemberStatus::Header(_) => headers += 1,
                            MemberStatus::End | MemberStatus::NeedsInput => {
                                assert_eq!(input, []);
                                break;
                            }
                            MemberStatus::OutputFull => unreachable!("short record"),
                        }
                    }
                    Err(_) => unreachable!("one sink refusal only"),
                }
            }
        }
        assert_eq!(decoder.finish(), Ok(()));
        assert_eq!((headers, decoder.members(), accepted), (1, 1, text.len()));
    }
    let raw = deflate::compress(text, Level::DEFAULT);
    let mut inflater = Inflater::new();
    let Err(FeedError::Sink {
        consumed,
        accepted: 0,
        error: (),
    }) = inflater.try_feed_with(&raw, |_| Err(()))
    else {
        unreachable!("first delivery refused")
    };
    let progress = inflater.try_feed_with(&raw[consumed..], |bytes| {
        assert_eq!(bytes, text);
        Ok::<_, ()>(())
    });
    assert_eq!(
        progress.map(|p| (p.status, p.written)),
        Ok((Status::StreamEnd, text.len()))
    );
}

fn main() {
    bounded_record();
    let data = b"abcXabcYabcZabcAabcBabcCabcDabcE";
    let dense = deflate::compress_dense(data);
    assert_eq!(inflate::decompress(&dense).as_deref(), Ok(data.as_slice()));
    let Some(chunk) = core::num::NonZeroUsize::new(8) else {
        unreachable!("positive chunk size")
    };
    let mut packed = Vec::new();
    gzip::ChunkEncoder::new(Level::DEFAULT, chunk).compress_into(data, &mut packed);
    let Ok(index) = gzip::GzipIndex::new(&packed, data.len() as u64, chunk) else {
        unreachable!("valid member")
    };
    let mut range = [0; 9];
    assert_eq!(index.read_at(5, &mut range), Ok(9));
    assert_eq!(range, data[5..14]);
    let message = b"the same words, the same words, the same words\n".repeat(200);
    let length = message.len() as u64;
    for level in (0..=9).filter_map(Level::new) {
        let framed = gzip::compress(&message, level);
        for chunk in [1, 13, 4096] {
            assert_eq!(unpack(&framed, chunk, length).as_ref(), Ok(&message));
        }
        let refused = unpack(&framed, 13, length - 1).map_err(|error| error.kind());
        let limit = length - 1;
        assert_eq!(refused, Err(ErrorKind::LimitExceeded { limit }));

        let idat = zlib::compress(&message, level);
        assert_eq!(
            zlib::decompress_with_limit(&idat, length).as_ref(),
            Ok(&message)
        );
        assert_eq!(
            zlib::decompress_with_limit(&idat, limit).map_err(|e| e.kind()),
            Err(ErrorKind::LimitExceeded { limit })
        );
        let raw = deflate::compress(&message, level);
        assert_eq!(inflate::decompress(&raw).as_ref(), Ok(&message));
    }

    let Ok(mut encoder) = Deflater::try_new(Level::DEFAULT) else {
        unreachable!("room for one encoder")
    };
    let mut damaged = Vec::new();
    for part in message.chunks(5_000) {
        assert!(gzip::try_reserve(&mut damaged, part.len()).is_ok());
        assert_eq!(
            gzip::append_member(&mut encoder, part, &mut damaged),
            Ok(())
        );
    }
    assert_eq!(unpack(&damaged, 13, length).as_ref(), Ok(&message));
    let first = gzip::compress(&message[..5_000], Level::DEFAULT);
    let expected = Some((message[..5_000].to_vec(), first.len()));
    assert_eq!(first_member(&damaged), Ok(expected));
    for (name, expected) in [
        (b"eight...\0".as_slice(), Ok(None)),
        (
            b"nine.....\0",
            Err(ErrorKind::NameLimitExceeded { limit: 8 }),
        ),
    ] {
        let mut named = first.clone();
        named[3] = 1 << 3;
        named.splice(10..10, name.iter().copied());
        assert_eq!(first_member(&named).map_err(|error| error.kind()), expected);
    }
    let trailer = damaged.len() - 8;
    damaged[trailer] ^= 1;
    let found = unpack(&damaged, 4096, length).map_err(|error| error.offset());
    assert_eq!(found, Err(trailer as u64));

    assert_eq!(common_prefix_len(b"prefix", b"preface"), 4);
}
