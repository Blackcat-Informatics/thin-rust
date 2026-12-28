// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every refusal with its offset, beside the nearest stream that is valid.
//!
//! The streams are built bit by bit from RFC 1951 and RFC 1952. The helper
//! `decode` checks each one a second time, one byte at a time.

use crate::support::{Bits, Random, canonical, decode, lines, member, text};
use thin_rust_crc32::Crc32;
use thin_rust_deflate::{
    Alphabet, Error, ErrorKind, GzipDecoder, Inflater, Level, deflate, gzip, inflate, zlib,
};

/// The kind and the offset of a refusal.
fn refusal<T>(result: Result<T, Error>) -> Option<(ErrorKind, u64)> {
    result.err().map(|error| (error.kind(), error.offset()))
}

/// The code lengths that give each of `symbols` its length.
fn lengths(count: usize, symbols: &[(usize, u8)]) -> Vec<u8> {
    let mut lengths = vec![0; count];
    for &(symbol, len) in symbols {
        lengths[symbol] = len;
    }
    lengths
}

/// A dynamic block of the literal `literal` alone, with `litlen` lengths.
fn dynamic(litlen: &[u8], literal: u8) -> Vec<u8> {
    let codes = canonical(litlen);
    let mut bits = Bits::default();
    bits.dynamic(litlen, &[0]);
    for symbol in [usize::from(literal), 256] {
        bits.code(codes[symbol], u32::from(litlen[symbol]));
    }
    bits.finish()
}

/// A fixed block of `prefix` and one match, and the offset after its distance
/// symbol.
fn fixed_match(prefix: &[u8], length: u32, distance: u32) -> (Vec<u8>, u64) {
    let mut bits = Bits::default();
    bits.header(true, 1);
    for &byte in prefix {
        bits.fixed(u32::from(byte));
    }
    bits.fixed(length);
    bits.code(distance, 5);
    let offset = bits.offset();
    bits.fixed(256);
    // Room for the fast loop, after the end of the stream.
    (bits.finish(), offset)
}

// --- DEFLATE -----------------------------------------------------------------

#[test]
fn an_empty_final_stored_block_decodes_to_nothing() {
    let mut bits = Bits::default();
    bits.stored(b"", true);
    let raw = bits.finish();
    assert_eq!(raw, [0x01, 0x00, 0x00, 0xff, 0xff]);
    assert_eq!(decode(&raw), Ok(Vec::new()));
}

#[test]
fn codes_of_fifteen_bits_decode() {
    // Lengths 1 to 15 and a second 15, a complete code of sixteen symbols. The
    // letter `z` and the end of the block take the two longest codes.
    let mut litlen = vec![0; 257];
    let symbols = (b'a'..=b'n')
        .map(usize::from)
        .chain([usize::from(b'z'), 256]);
    for (symbol, len) in symbols.zip((1..=15).chain([15])) {
        litlen[symbol] = len;
    }
    let codes = canonical(&litlen);
    let mut bits = Bits::default();
    bits.dynamic(&litlen, &[0]);
    let message = b"zanakinz mild decadence";
    let message: Vec<u8> = message
        .iter()
        .copied()
        .filter(|&b| litlen[usize::from(b)] > 0)
        .collect();
    for symbol in message.iter().map(|&b| usize::from(b)).chain([256]) {
        bits.code(codes[symbol], u32::from(litlen[symbol]));
    }
    assert_eq!(decode(&bits.finish()), Ok(message));
}

#[test]
fn the_longest_match_at_the_longest_distance_decodes() {
    let pattern = Random::new(77).bytes(32_768);
    let mut bits = Bits::default();
    bits.stored(&pattern, false);
    bits.header(true, 1);
    bits.fixed(285);
    bits.code(29, 5);
    bits.put(32_768 - 24_577, 13);
    bits.fixed(256);
    let expected = [pattern.as_slice(), &pattern[..258]].concat();
    assert_eq!(decode(&bits.finish()), Ok(expected));
}

#[test]
fn a_single_distance_code_of_one_bit_decodes() {
    // RFC 1951 §3.2.7: one distance code takes one bit and leaves the other
    // code unused.
    let litlen = lengths(258, &[(usize::from(b'r'), 1), (256, 2), (257, 2)]);
    let codes = canonical(&litlen);
    let block = |distance: u32| {
        let mut bits = Bits::default();
        bits.dynamic(&litlen, &[1]);
        bits.code(codes[usize::from(b'r')], 1);
        bits.code(codes[257], 2);
        let at = bits.offset();
        bits.code(distance, 1);
        bits.code(codes[256], 2);
        bits.put(0, 8);
        (bits.finish(), at)
    };
    let (raw, _) = block(0);
    assert_eq!(decode(&raw[..raw.len() - 1]), Ok(b"rrrr".to_vec()));
    let kind = ErrorKind::InvalidCode {
        alphabet: Alphabet::Distance,
    };
    let (raw, at) = block(1);
    assert_eq!(refusal(decode(&raw)), Some((kind, at)));
}

#[test]
fn a_reserved_block_type_is_refused() {
    let litlen = lengths(257, &[(usize::from(b'q'), 1), (256, 1)]);
    assert_eq!(decode(&dynamic(&litlen, b'q')), Ok(b"q".to_vec()));
    let mut bits = Bits::default();
    bits.stored(b"abc", false);
    let at = bits.offset();
    bits.header(true, 3);
    let expected = (ErrorKind::InvalidBlockType, at);
    assert_eq!(refusal(decode(&bits.finish())), Some(expected));
}

#[test]
fn a_stored_length_without_its_complement_is_refused() {
    let mut bits = Bits::default();
    bits.stored(b"abc", true);
    let mut raw = bits.finish();
    assert_eq!(decode(&raw), Ok(b"abc".to_vec()));
    raw[3] ^= 1;
    let kind = ErrorKind::StoredLengthMismatch {
        len: 3,
        nlen: !3 ^ 1,
    };
    assert_eq!(refusal(decode(&raw)), Some((kind, 1)));
}

#[test]
fn a_distance_before_the_stream_is_refused() {
    // Length 3 at distance 2 repeats `aba`. Distance 3 has no first byte.
    assert_eq!(decode(&fixed_match(b"ab", 257, 1).0), Ok(b"ababa".to_vec()));
    let (raw, at) = fixed_match(b"ab", 257, 2);
    let kind = ErrorKind::DistanceTooFar {
        distance: 3,
        available: 2,
    };
    assert_eq!(refusal(decode(&raw)), Some((kind, at)));
}

#[test]
fn symbols_that_never_occur_are_refused() {
    assert_eq!(decode(&fixed_match(b"x", 285, 0).0), Ok(vec![b'x'; 259]));
    for symbol in [286, 287] {
        // One literal of eight bits after three bits of header.
        let kind = ErrorKind::InvalidLengthSymbol { symbol };
        let (raw, _) = fixed_match(b"x", u32::from(symbol), 0);
        assert_eq!(refusal(decode(&raw)), Some((kind, 1)));
    }
    for symbol in [30, 31] {
        // A length symbol of seven bits as well.
        let kind = ErrorKind::InvalidDistanceSymbol { symbol };
        let (raw, _) = fixed_match(b"x", 257, u32::from(symbol));
        assert_eq!(refusal(decode(&raw)), Some((kind, 2)));
    }
}

#[test]
fn an_impossible_set_of_code_lengths_is_refused() {
    let mut litlen = lengths(257, &[(usize::from(b'a'), 1), (256, 1)]);
    assert_eq!(decode(&dynamic(&litlen, b'a')), Ok(b"a".to_vec()));
    litlen[usize::from(b'b')] = 1;
    let mut bits = Bits::default();
    bits.dynamic(&litlen, &[0]);
    let at = bits.offset();
    bits.put(0, 8);
    let kind = ErrorKind::OversubscribedCode {
        alphabet: Alphabet::LiteralLength,
    };
    assert_eq!(refusal(decode(&bits.finish())), Some((kind, at)));
}

#[test]
fn a_pattern_without_a_code_is_refused() {
    // Lengths 1 and 2 leave the pattern `11` unassigned.
    let litlen = lengths(257, &[(usize::from(b'a'), 1), (256, 2)]);
    let mut bits = Bits::default();
    bits.dynamic(&litlen, &[0]);
    let at = bits.offset();
    bits.put(u32::MAX, 16);
    let kind = ErrorKind::InvalidCode {
        alphabet: Alphabet::LiteralLength,
    };
    assert_eq!(refusal(decode(&bits.finish())), Some((kind, at)));
}

#[test]
fn more_than_286_length_codes_are_refused() {
    let block = |count| dynamic(&lengths(count, &[(usize::from(b'k'), 1), (256, 1)]), b'k');
    assert_eq!(decode(&block(286)), Ok(b"k".to_vec()));
    for count in [287_u16, 288] {
        let kind = ErrorKind::TooManyLengthCodes { count };
        assert_eq!(refusal(decode(&block(usize::from(count)))), Some((kind, 0)));
    }
}

#[test]
fn a_block_that_cannot_end_is_refused() {
    let litlen = lengths(257, &[(usize::from(b'e'), 1), (usize::from(b'f'), 1)]);
    let mut bits = Bits::default();
    bits.dynamic(&litlen, &[0]);
    let at = bits.offset();
    bits.put(0, 8);
    let expected = (ErrorKind::MissingEndOfBlock, at);
    assert_eq!(refusal(decode(&bits.finish())), Some(expected));
}

/// A final dynamic block with 257 literal/length codes and one distance code.
/// Its lengths are the code-length symbols `runs`, each with its extra bits,
/// under a code of five bits for all 19 symbols, and `last` is the code of the
/// end of the block. The offset is the one after all runs but the last.
fn runs(runs: &[(u32, u32)], last: (u32, u32)) -> (Vec<u8>, u64) {
    let mut bits = Bits::default();
    bits.header(true, 2);
    bits.put(0, 10);
    bits.put(15, 4);
    (0..19).for_each(|_| bits.put(5, 3));
    let mut at = 0;
    for &(symbol, extra) in runs {
        at = bits.offset();
        bits.code(symbol, 5);
        bits.put(
            extra,
            match symbol {
                16 => 2,
                17 => 3,
                18 => 7,
                _ => 0,
            },
        );
    }
    bits.code(last.0, last.1);
    (bits.finish(), at)
}

#[test]
fn a_repeat_needs_a_length_before_it() {
    // Symbol 0 takes three bits and 16 copies that to symbols 1 to 3. The end
    // of the block is the fifth code of three bits.
    let rest = [(18, 127), (18, 103), (3, 0), (0, 0)];
    let (raw, _) = runs(&[[(3, 0), (16, 0)].as_slice(), &rest].concat(), (4, 3));
    assert_eq!(decode(&raw), Ok(Vec::new()));
    let (raw, _) = runs(&[[(16, 0), (16, 0)].as_slice(), &rest].concat(), (4, 3));
    // 17 bits of counts and 57 of code-length code come first.
    let expected = (ErrorKind::RepeatWithoutPrevious, 74 / 8);
    assert_eq!(refusal(decode(&raw)), Some(expected));
}

#[test]
fn a_run_past_the_declared_lengths_is_refused() {
    let start = [(1, 0), (18, 127), (18, 106), (1, 0)];
    let (raw, _) = runs(&[start.as_slice(), &[(0, 0)]].concat(), (1, 1));
    assert_eq!(decode(&raw), Ok(Vec::new()));
    let (raw, at) = runs(&[start.as_slice(), &[(17, 0)]].concat(), (1, 1));
    let expected = (ErrorKind::CodeLengthsOverrun, at);
    assert_eq!(refusal(decode(&raw)), Some(expected));
}

#[test]
fn bytes_after_the_last_block_are_refused_or_reported() {
    let mut raw = deflate::compress(b"whole", Level::DEFAULT);
    let end = raw.len() as u64;
    raw.extend_from_slice(b"next");
    let expected = (ErrorKind::TrailingData, end);
    assert_eq!(refusal(inflate::decompress(&raw)), Some(expected));
}

#[test]
fn every_truncation_is_refused_at_the_end_of_the_input() {
    let data = text(5000, 1);
    let framed = gzip::compress(&data, Level::DEFAULT);
    for cut in 0..framed.len() {
        let kind = if cut == 0 {
            ErrorKind::Empty
        } else {
            ErrorKind::Truncated
        };
        let found = refusal(gzip::decompress(&framed[..cut]));
        assert_eq!(found, Some((kind, cut as u64)));
    }
    let raw = deflate::compress(&data, Level::DEFAULT);
    for cut in 0..raw.len() {
        let expected = (ErrorKind::Truncated, cut as u64);
        assert_eq!(refusal(inflate::decompress(&raw[..cut])), Some(expected));
    }
}

// --- Limits ------------------------------------------------------------------

#[test]
fn output_beyond_the_limit_is_refused() {
    let zeros = vec![0; 100_000];
    for data in [zeros.as_slice(), &lines(100_000, 31), &text(300, 2)] {
        for level in [Level::NONE, Level::DEFAULT] {
            let raw = deflate::compress(data, level);
            let exact = data.len() as u64;
            let whole = inflate::decompress_with_limit(&raw, exact);
            assert_eq!(whole.as_deref(), Ok(data));
            for limit in [0, 1, exact / 2, exact - 1] {
                let found = inflate::decompress_with_limit(&raw, limit);
                let kind = ErrorKind::LimitExceeded { limit };
                assert_eq!(found.map_err(|error| error.kind()), Err(kind));
            }
        }
    }
    // Four stored bytes begin at offset 5. The third one is the first refused.
    let raw = deflate::compress(b"four", Level::NONE);
    let expected = (ErrorKind::LimitExceeded { limit: 2 }, 7);
    assert_eq!(
        refusal(inflate::decompress_with_limit(&raw, 2)),
        Some(expected)
    );
}

/// The offset is that of the first symbol whose output does not fit whole, in
/// each kind of block.
#[test]
fn a_limit_is_refused_at_the_first_symbol_that_does_not_fit() {
    // `x`, a match of 258 at the distance 1, and `y`.
    let mut fixed = Bits::default();
    fixed.header(true, 1);
    fixed.fixed(u32::from(b'x'));
    let match_at = fixed.offset();
    fixed.fixed(285);
    fixed.code(0, 5);
    let after = fixed.offset();
    fixed.fixed(u32::from(b'y'));
    fixed.fixed(256);
    // The same with codes that begin the match at another byte.
    let mut litlen = vec![0; 286];
    for symbol in *b"xy" {
        litlen[usize::from(symbol)] = 9;
    }
    (litlen[256], litlen[285]) = (2, 15);
    let codes = canonical(&litlen);
    let mut dynamic = Bits::default();
    dynamic.dynamic(&litlen, &[1]);
    let put = |bits: &mut Bits, symbol: usize| {
        let at = bits.offset();
        bits.code(codes[symbol], u32::from(litlen[symbol]));
        at
    };
    let first = put(&mut dynamic, usize::from(b'x'));
    let dynamic_match = put(&mut dynamic, 285);
    dynamic.code(0, 1);
    let last = put(&mut dynamic, usize::from(b'y'));
    put(&mut dynamic, 256);
    assert!(first < dynamic_match && dynamic_match < last);

    for (raw, at) in [
        (fixed.finish(), [0, match_at, after]),
        (dynamic.finish(), [first, dynamic_match, last]),
    ] {
        assert_eq!(inflate::decompress(&raw).map(|out| out.len()), Ok(260));
        // The match straddles every limit from 2 to 258.
        for (limit, offset) in [
            (0, at[0]),
            (1, at[1]),
            (2, at[1]),
            (100, at[1]),
            (258, at[1]),
            (259, at[2]),
        ] {
            let expected = Some((ErrorKind::LimitExceeded { limit }, offset));
            let found = inflate::decompress_with_limit(&raw, limit);
            assert_eq!(refusal(found), expected);
            // The same when the input arrives one byte at a time.
            let mut inflater = Inflater::new();
            inflater.set_limit(limit);
            let mut out = Vec::new();
            let found = raw
                .chunks(1)
                .find_map(|byte| inflater.feed_to_vec(byte, &mut out).err());
            assert_eq!(found.map(|error| (error.kind(), error.offset())), expected);
        }
    }
}

/// A match that passes the limit after the window has moved.
#[test]
fn a_limit_is_refused_at_a_match_of_a_long_stream() {
    let mut raw = Bits::default();
    raw.header(true, 1);
    raw.fixed(u32::from(b'x'));
    let mut starts = Vec::new();
    for _ in 0..2000 {
        starts.push(raw.offset());
        raw.fixed(285);
        raw.code(0, 5);
    }
    raw.fixed(256);
    let raw = raw.finish();
    for (at, &start) in starts.iter().enumerate().step_by(37) {
        for limit in [1 + 258 * at as u64, 258 * at as u64 + 258] {
            let expected = Some((ErrorKind::LimitExceeded { limit }, start));
            let found = inflate::decompress_with_limit(&raw, limit);
            assert_eq!(refusal(found), expected);
        }
    }
}

/// The limit bounds the memory of the result as well as its length.
#[test]
fn a_result_has_no_room_past_the_limit() {
    for len in [1, 1000, 190_000, 1_500_000] {
        let data = lines(len, 5);
        let limit = len as u64;
        let raw = deflate::compress(&data, Level::DEFAULT);
        let file = gzip::compress(&data, Level::DEFAULT);
        let mut decoder = GzipDecoder::new();
        decoder.set_limit(limit);
        let mut parts = Vec::new();
        for part in file.chunks(1000) {
            assert!(decoder.feed_to_vec(part, &mut parts).is_ok());
        }
        for out in [
            inflate::decompress_with_limit(&raw, limit),
            gzip::decompress_with_limit(&file, limit),
            decoder.finish().map(|()| parts),
        ] {
            assert!(out.is_ok_and(|out| out == data && out.capacity() <= len));
        }
    }
}

#[test]
fn a_small_input_that_expands_without_end_stops_at_the_limit() {
    let mut deflater = deflate::Deflater::new(Level::DEFAULT);
    let mut bomb = Vec::new();
    let chunk = vec![0; 1 << 20];
    (0..64).for_each(|_| deflater.write(&chunk, &mut bomb));
    deflater.finish(&mut bomb);
    assert!(bomb.len() < 128 << 10);
    let limit = 1 << 20;
    let kind = ErrorKind::LimitExceeded { limit };
    let refused = inflate::decompress_with_limit(&bomb, limit);
    assert_eq!(refused.map_err(|error| error.kind()), Err(kind));
}

#[test]
fn a_limit_spans_all_gzip_members() {
    let one = gzip::compress(b"four", Level::NONE);
    let two = [one.as_slice(), &one].concat();
    assert_eq!(
        gzip::decompress_with_limit(&two, 8),
        Ok(b"fourfour".to_vec())
    );
    // Ten bytes of header and five of block header before the refused byte.
    let at = one.len() as u64 + 10 + 5 + 3;
    let expected = (ErrorKind::LimitExceeded { limit: 7 }, at);
    assert_eq!(
        refusal(gzip::decompress_with_limit(&two, 7)),
        Some(expected)
    );
}

/// After a reset a decoder reads the next file as a new one does, whatever it
/// read before, and the limit applies in full.
#[test]
fn a_reset_decoder_reads_the_next_file() {
    let data = lines(600, 9);
    let file = gzip::compress(&data, Level::DEFAULT);
    let changed = |at: usize, byte: u8| {
        let mut file = file.clone();
        file[at] ^= byte;
        file
    };
    // A header with a checksum that is not that of its bytes.
    let mut header = file.clone();
    header[3] = 2;
    header.splice(10..10, [0, 0]);
    let end = file.len();
    let before = [
        file.clone(),
        [file.as_slice(), &gzip::compress(&data[..400], Level::NONE)].concat(),
        Vec::new(),
        file[..5].to_vec(),
        file[..end / 2].to_vec(),
        file[..end - 3].to_vec(),
        b"text".to_vec(),
        changed(2, 1),
        changed(3, 0x80),
        header,
        changed(10, 6),
        changed(end - 8, 1),
        changed(end - 1, 1),
        [file.as_slice(), b"more"].concat(),
        [file.as_slice(), &file].concat(),
    ];
    let mut decoder = GzipDecoder::new();
    decoder.set_limit(1000);
    let mut kinds = Vec::new();
    for first in &before {
        let mut out = Vec::new();
        let read = decoder
            .feed_to_vec(first, &mut out)
            .and_then(|_| decoder.finish());
        kinds.push(read.err().map(|error| error.kind()));
        decoder.reset();
        out.clear();
        assert_eq!((decoder.members(), decoder.total_out()), (0, 0));
        assert!(decoder.feed_to_vec(&file, &mut out).is_ok());
        assert_eq!(decoder.finish(), Ok(()), "after {:?}", kinds.last());
        assert_eq!((decoder.members(), decoder.total_out()), (1, 600));
        assert_eq!(out, data);
        decoder.reset();
    }
    // Each file before was accepted or refused for a reason of its own.
    assert_eq!(kinds.iter().filter(|kind| kind.is_none()).count(), 2);
    kinds.sort_by_key(|kind| format!("{kind:?}"));
    kinds.dedup();
    assert_eq!(kinds.len(), 12, "{kinds:?}");

    // Without a reset the second file is a second member under one limit.
    let mut out = Vec::new();
    assert!(decoder.feed_to_vec(&file, &mut out).is_ok());
    let refused = decoder.feed_to_vec(&file, &mut out);
    let limit = ErrorKind::LimitExceeded { limit: 1000 };
    assert_eq!(refused.map_err(|error| error.kind()), Err(limit));
}

// --- gzip --------------------------------------------------------------------

#[test]
fn a_header_with_every_optional_field_decodes() {
    let payload = b"payload with every header field";
    let mut framed = vec![0x1f, 0x8b, 8, 0b1_1111, 1, 2, 3, 4, 0, 3];
    framed.extend_from_slice(b"\x05\0XY\x01\0Zname.nt\0a comment\0");
    let [low, high, ..] = Crc32::checksum(&framed).to_le_bytes();
    let at = framed.len();
    framed.extend_from_slice(&[low, high]);
    let body = deflate::compress(payload, Level::DEFAULT);
    framed.extend_from_slice(&member(0, &body, payload)[10..]);
    assert_eq!(gzip::decompress(&framed), Ok(payload.to_vec()));
    // The same, one byte at a time.
    let mut decoder = GzipDecoder::new();
    let mut out = Vec::new();
    for byte in framed.chunks(1) {
        assert!(decoder.feed_to_vec(byte, &mut out).is_ok());
    }
    assert_eq!(decoder.finish(), Ok(()));
    assert_eq!(out, payload);

    framed[at] ^= 1;
    let stored = u16::from_le_bytes([low ^ 1, high]);
    let computed = u16::from_le_bytes([low, high]);
    let kind = ErrorKind::HeaderCrcMismatch { stored, computed };
    assert_eq!(refusal(gzip::decompress(&framed)), Some((kind, at as u64)));

    // The extra field, name and comment also work without a header checksum.
    framed[3] &= !2;
    framed.drain(at..at + 2);
    assert_eq!(gzip::decompress(&framed), Ok(payload.to_vec()));
}

#[test]
fn a_foreign_header_is_refused() {
    let body = deflate::compress(b"flags", Level::DEFAULT);
    // The text flag alone is defined and changes nothing.
    for flags in [0, 1] {
        let framed = member(flags, &body, b"flags");
        assert_eq!(gzip::decompress(&framed), Ok(b"flags".to_vec()));
    }
    for flags in [1 << 5, 1 << 6, 1 << 7] {
        let kind = ErrorKind::ReservedFlags { flags };
        let found = refusal(gzip::decompress(&member(flags, &body, b"flags")));
        assert_eq!(found, Some((kind, 3)));
    }
    let mut framed = member(0, &body, b"flags");
    for method in [0, 7, 9, 255] {
        framed[2] = method;
        let kind = ErrorKind::UnsupportedMethod { method };
        assert_eq!(refusal(gzip::decompress(&framed)), Some((kind, 2)));
    }
    for input in [b"plain".as_slice(), b"\x1f\x8c"] {
        let expected = (ErrorKind::NotGzip, 0);
        assert_eq!(refusal(gzip::decompress(input)), Some(expected));
    }
}

#[test]
fn a_trailer_that_does_not_match_is_refused_in_any_member() {
    let one = gzip::compress(b"first member", Level::DEFAULT);
    let two = gzip::compress(b"second member", Level::DEFAULT);
    let good = [one.as_slice(), &two].concat();
    assert_eq!(
        gzip::decompress(&good),
        Ok(b"first membersecond member".to_vec())
    );
    let members = [
        (one.len(), b"first member".as_slice()),
        (good.len(), b"second member"),
    ];
    for (index, (end, payload)) in (0..).zip(members) {
        let crc = Crc32::checksum(payload);
        let mut bad = good.clone();
        bad[end - 8] ^= 1;
        let kind = ErrorKind::CrcMismatch {
            member: index,
            stored: crc ^ 1,
            computed: crc,
        };
        let expected = (kind, end as u64 - 8);
        assert_eq!(refusal(gzip::decompress(&bad)), Some(expected));

        bad[end - 8] ^= 1;
        bad[end - 1] ^= 1;
        let Ok(size) = u32::try_from(payload.len()) else {
            unreachable!("a short payload")
        };
        let stored = size | 1 << 24;
        let kind = ErrorKind::SizeMismatch {
            member: index,
            stored,
            computed: size,
        };
        let expected = (kind, end as u64 - 4);
        assert_eq!(refusal(gzip::decompress(&bad)), Some(expected));
    }
}

#[test]
fn a_fault_in_the_body_is_placed_in_the_whole_input() {
    let one = gzip::compress(b"one", Level::DEFAULT);
    let bad = [one.as_slice(), &member(0, &[0b111], b"")].concat();
    let expected = (ErrorKind::InvalidBlockType, one.len() as u64 + 10);
    assert_eq!(refusal(gzip::decompress(&bad)), Some(expected));
}

#[test]
fn what_follows_the_last_member_must_be_a_member() {
    let one = gzip::compress(b"member", Level::DEFAULT);
    let end = one.len() as u64;
    for garbage in [b"\0".as_slice(), b"\0\0\0\0", b"x", b"\x1f\0", b"\n"] {
        let found = refusal(gzip::decompress(&[one.as_slice(), garbage].concat()));
        assert_eq!(
            found,
            Some((ErrorKind::TrailingGarbage, end)),
            "{garbage:?}"
        );
    }
    // The first byte of a member alone is an unfinished one.
    let found = refusal(gzip::decompress(&[one.as_slice(), b"\x1f"].concat()));
    assert_eq!(found, Some((ErrorKind::Truncated, end + 1)));
    // An empty member is a member.
    let empty = member(0, &[0x03, 0x00], b"");
    assert_eq!(
        gzip::decompress(&[one, empty].concat()),
        Ok(b"member".to_vec())
    );
}

#[test]
fn zlib_png_row_and_frame_boundaries() {
    // One unfiltered red RGB pixel, compressed by zlib 1.3.1.
    let row = [0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0, 0, 3, 1, 1, 0];
    assert_eq!(zlib::decompress_with_limit(&row, 4), Ok(vec![0, 255, 0, 0]));
    for end in 0..row.len() {
        assert_eq!(
            refusal(zlib::decompress_with_limit(&row[..end], 4)),
            Some((ErrorKind::Truncated, end as u64))
        );
    }
    for (header, kind, offset) in [
        ([0x77, 0], ErrorKind::InvalidZlibHeader, 0),
        ([0x88, 28], ErrorKind::InvalidZlibHeader, 0),
        ([0x78, 0], ErrorKind::InvalidZlibHeader, 1),
        ([0x78, 32], ErrorKind::PresetDictionary, 1),
    ] {
        assert_eq!(
            refusal(zlib::decompress_with_limit(&header, 4)),
            Some((kind, offset))
        );
    }
    assert_eq!(
        refusal(zlib::decompress_with_limit(&[0x78, 1, 7], 4)),
        Some((ErrorKind::InvalidBlockType, 2))
    );
    assert_eq!(
        refusal(zlib::decompress_with_limit(&row.repeat(2), 4)),
        Some((ErrorKind::TrailingData, 12))
    );
    let mut damaged = row;
    damaged[11] = 1;
    assert_eq!(
        refusal(zlib::decompress_with_limit(&damaged, 4)),
        Some((
            ErrorKind::AdlerMismatch {
                stored: 0x0301_0101,
                computed: 0x0301_0100
            },
            8
        ))
    );
}

#[test]
fn zlib_declared_history_bounds_matches() {
    let mut block: Vec<_> = (0..=255_u8).collect();
    block.push(0);
    let data = block.repeat(3);
    let mut packed = zlib::compress(&data, Level::BEST);
    packed[..2].copy_from_slice(&[0x18, 0x19]); // 512 bytes
    assert_eq!(zlib::decompress_with_limit(&packed, 771), Ok(data));
    packed[..2].copy_from_slice(&[8, 29]); // 256 bytes
    assert!(matches!(
        refusal(zlib::decompress_with_limit(&packed, 771)),
        Some((ErrorKind::DistanceTooFar { available: 256, .. }, _))
    ));
}

#[test]
fn zlib_stored_empty_stream_and_large_checksum() {
    assert_eq!(
        zlib::compress(&[], Level::NONE),
        [0x78, 1, 1, 0, 0, 255, 255, 0, 0, 0, 1]
    );
    let packed = zlib::compress(&[255; 12_000], Level::DEFAULT);
    assert!(packed.ends_with(&0x09b1_b3d3_u32.to_be_bytes()));
}
