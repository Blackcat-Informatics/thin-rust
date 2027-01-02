// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The items that need no owned result: every rendering and reading entry
//! point, every encoding path this host runs, the RFC 4648 §10 vectors, the
//! formatter options, the refusals of each reader beside the valid neighbour
//! each still accepts, and [`Digest32`].

#![forbid(unsafe_code)]

mod support;

use support::{digits, sample};
use thin_rust_hex::{
    Digest32, HexBackend, HexError, Lower, SHORT_MAX, Upper, byte_digits, byte_digits_upper,
    decode_32, decode_32_canonical, decode_canonical_in_place, decode_canonical_to_slice,
    decode_in_place, decode_to_slice, decoded_bytes, decoded_bytes_canonical, decoded_len,
    encode_to_slice, encode_upper_to_slice, nibble, nibble_canonical, parse_u32,
};

type Reader = fn(&str, &mut [u8]) -> Result<usize, HexError>;

/// `text` through `reader` into a buffer of exactly the needed size.
fn read(reader: Reader, text: &str) -> Result<Vec<u8>, HexError> {
    let mut bytes = vec![0; text.len() / 2];
    assert_eq!(reader(text, &mut bytes)?, bytes.len(), "{text:?}");
    Ok(bytes)
}

fn any(text: &str) -> Result<Vec<u8>, HexError> {
    read(decode_to_slice, text)
}

fn canonical(text: &str) -> Result<Vec<u8>, HexError> {
    read(decode_canonical_to_slice, text)
}

/// `bytes` on one path, into a buffer of exactly the needed size.
fn on(backend: HexBackend, bytes: &[u8], upper: bool) -> Option<Vec<u8>> {
    let mut out = vec![0; 2 * bytes.len()];
    if upper {
        backend.encode_upper(bytes, &mut out)?;
    } else {
        backend.encode(bytes, &mut out)?;
    }
    Some(out)
}

/// Lengths up to twice the longest inline one, each from every first byte, so
/// that every byte value occurs at every position.
fn every_first_byte() -> impl Iterator<Item = Vec<u8>> {
    (0..=2 * SHORT_MAX).flat_map(|len| {
        (0..=u8::MAX).map(move |first| {
            (0..=u8::MAX)
                .map(|step| first.wrapping_add(step))
                .take(len)
                .collect()
        })
    })
}

#[test]
fn every_byte_renders_at_every_position_through_every_entry_point() {
    let mut buffer = [0; 4 * SHORT_MAX + 3];
    for input in every_first_byte() {
        let (lower, upper) = (digits(&input, false), digits(&input, true));
        assert_eq!(Lower(&input).to_string(), lower);
        assert_eq!(Upper(&input).to_string(), upper);
        assert_eq!(encode_to_slice(&input, &mut buffer), Ok(lower.as_str()));
        assert_eq!(
            encode_upper_to_slice(&input, &mut buffer),
            Ok(upper.as_str())
        );
        for backend in HexBackend::all_available() {
            let name = backend.name();
            assert_eq!(
                on(backend, &input, false).as_deref(),
                Some(lower.as_bytes()),
                "{name}"
            );
            assert_eq!(
                on(backend, &input, true).as_deref(),
                Some(upper.as_bytes()),
                "{name}"
            );
        }
    }
}

/// The canonical reader refuses the uppercase rendering at its first letter.
#[test]
fn every_rendering_reads_back_through_every_reader() {
    for input in every_first_byte() {
        let (lower, upper) = (digits(&input, false), digits(&input, true));
        // Mixed case: each digit takes the case of its position's parity.
        let mixed: String = lower
            .chars()
            .zip(upper.chars())
            .enumerate()
            .map(|(at, (l, u))| if at % 2 == 0 { l } else { u })
            .collect();
        for text in [&lower, &upper, &mixed] {
            assert_eq!(any(text).as_ref(), Ok(&input), "{text}");
            let iter = decoded_bytes(text).expect("valid pairs");
            assert_eq!(iter.len(), input.len());
            assert!(iter.eq(input.iter().copied()));
            let mut digits = text.as_bytes().to_vec();
            assert_eq!(decode_in_place(&mut digits), Ok(input.as_slice()));
            assert_eq!(&digits[input.len()..], &text.as_bytes()[input.len()..]);
            assert_eq!(decoded_len(text), Ok(input.len()), "{text}");
        }
        assert_eq!(canonical(&lower).as_ref(), Ok(&input), "{lower}");
        let mut digits = lower.as_bytes().to_vec();
        assert_eq!(decode_canonical_in_place(&mut digits), Ok(input.as_slice()));
        assert!(
            decoded_bytes_canonical(&lower)
                .expect("lowercase")
                .eq(input.iter().copied())
        );
        let letter = upper.bytes().position(|b| b.is_ascii_uppercase());
        match letter {
            None => assert_eq!(canonical(&upper).as_ref(), Ok(&input)),
            Some(offset) => assert_eq!(
                canonical(&upper),
                Err(HexError::InvalidDigit {
                    offset,
                    byte: upper.as_bytes()[offset],
                })
            ),
        }
        let digest = <[u8; 32]>::try_from(input.as_slice()).ok();
        for text in [&lower, &upper, &mixed] {
            assert_eq!(decode_32(text), digest, "{text}");
        }
        assert_eq!(decode_32_canonical(&lower), digest, "{lower}");
        assert_eq!(
            decode_32_canonical(&upper),
            digest.filter(|_| letter.is_none())
        );
    }
}

/// Alone, and as either digit of a pair. The expected value is that of
/// `char::to_digit`.
#[test]
fn every_byte_reads_as_its_digit_or_is_refused_with_its_offset() {
    for byte in 0..=u8::MAX {
        let value = char::from(byte)
            .to_digit(16)
            .and_then(|value| u8::try_from(value).ok());
        let lowercase = value.filter(|_| !byte.is_ascii_uppercase());
        assert_eq!(nibble(byte), value, "{byte:#04x}");
        assert_eq!(nibble_canonical(byte), lowercase, "{byte:#04x}");
        for (pair, offset, shift) in [([byte, b'0'], 0, 4), ([b'0', byte], 1, 0)] {
            let Ok(text) = core::str::from_utf8(&pair) else {
                // A byte at or above 0x80 is not text alone; whole characters
                // have a test of their own.
                assert!(byte >= 0x80);
                continue;
            };
            let expected = |value: Option<u8>| {
                value
                    .map(|value| vec![value << shift])
                    .ok_or(HexError::InvalidDigit { offset, byte })
            };
            assert_eq!(any(text), expected(value), "{text:?}");
            assert_eq!(canonical(text), expected(lowercase), "{text:?}");
        }
    }
}

/// Every ASCII byte at every one of the 64 positions of an otherwise valid
/// digest: each invalid class and the uppercase letters only the canonical
/// reader refuses.
#[test]
fn fixed_readers_judge_every_ascii_byte_at_every_position() {
    let lower = "fedcba9876543210".repeat(4);
    let mixed = "FEDcba9876543210".repeat(4);
    for base in [&mixed, &lower] {
        let base_is_lowercase = base == &lower;
        assert!(decode_32(base).is_some());
        assert_eq!(decode_32_canonical(base).is_some(), base_is_lowercase);
        for position in 0..64 {
            for byte in 0..0x80_u8 {
                let mut text = base.clone();
                text.replace_range(position..=position, char::from(byte).encode_utf8(&mut [0]));
                let accepted = byte.is_ascii_hexdigit();
                assert_eq!(decode_32(&text).is_some(), accepted, "{text:?}");
                assert_eq!(
                    decode_32_canonical(&text).is_some(),
                    base_is_lowercase && accepted && !byte.is_ascii_uppercase(),
                    "{text:?}"
                );
                if accepted {
                    assert!(decoded_len(&text).is_ok(), "{text:?}");
                } else {
                    let offset = position;
                    assert_eq!(
                        decoded_len(&text),
                        Err(HexError::InvalidDigit { offset, byte })
                    );
                }
            }
        }
    }
}

/// A character outside ASCII is refused at its first byte, at every position
/// it fits, whatever its width.
#[test]
fn readers_refuse_non_ascii_at_the_first_byte_of_the_character() {
    let lower = "fedcba9876543210".repeat(4);
    let mut seen = [false; 256];
    let two = ('\u{80}'..='\u{7ff}').step_by(7);
    let three = ('\u{800}'..='\u{ffff}').step_by(509);
    let four = ('\u{10000}'..='\u{10ffff}').step_by(40_009);
    for character in two.chain(three).chain(four) {
        let mut buffer = [0; 4];
        let encoded = character.encode_utf8(&mut buffer);
        for byte in encoded.bytes() {
            seen[usize::from(byte)] = true;
        }
        for position in 0..=64 - encoded.len() {
            let mut text = lower.clone();
            text.replace_range(position..position + encoded.len(), encoded);
            assert_eq!(decode_32(&text), None, "{text:?}");
            assert_eq!(decode_32_canonical(&text), None, "{text:?}");
            let refusal = HexError::InvalidDigit {
                offset: position,
                byte: encoded.as_bytes()[0],
            };
            assert_eq!(decoded_len(&text), Err(refusal));
        }
    }
    assert!(
        (0x80..=0xbf).chain(0xc2..=0xf4).all(|byte| seen[byte]),
        "every continuation and lead byte is exercised"
    );
}

/// INVARIANT: the digits of one byte are those the slice encoder writes for it.
#[test]
fn the_digits_of_one_byte_equal_the_slice_encoding() {
    for byte in 0..=u8::MAX {
        let mut out = [0; 2];
        assert_eq!(
            encode_to_slice(&[byte], &mut out).map(str::as_bytes),
            Ok(&byte_digits(byte)[..])
        );
        assert_eq!(
            encode_upper_to_slice(&[byte], &mut out).map(str::as_bytes),
            Ok(&byte_digits_upper(byte)[..])
        );
    }
}

#[test]
fn fixed_readers_refuse_every_length_but_64() {
    for len in [0, 1, 2, 31, 32, 62, 63, 65, 66, 128] {
        let text = "a".repeat(len);
        assert_eq!(decode_32(&text), None, "length {len}");
        assert_eq!(decode_32_canonical(&text), None, "length {len}");
    }
    let text = "a".repeat(64);
    assert_eq!(decode_32(&text), Some([0xaa; 32]));
    assert_eq!(decode_32_canonical(&text), Some([0xaa; 32]));
}

/// An odd number of digits is refused before any digit is judged. The even
/// neighbour one digit shorter is read.
#[test]
fn readers_refuse_an_odd_length_beside_its_even_neighbour() {
    for text in ["a", "abc", "0g0", "zzz"] {
        let refusal = HexError::OddLength { len: text.len() };
        assert_eq!(any(text), Err(refusal));
        assert_eq!(canonical(text), Err(refusal));
        assert_eq!(refusal.offset(), text.len() - 1);
    }
    assert_eq!(any("ab"), Ok(vec![0xab]));
    assert_eq!(any(""), Ok(vec![]));
    assert_eq!(canonical(""), Ok(vec![]));
}

#[test]
fn compact_checks_the_entire_buffer_before_the_first_write() {
    for (offset, byte) in [(0, b'g'), (15, 0xff), (16, 0), (65, b':')] {
        let mut digits = [b'1'; 66];
        digits[offset] = byte;
        let before = digits;
        let error = HexError::InvalidDigit { offset, byte };
        assert_eq!(decode_in_place(&mut digits), Err(error));
        assert_eq!(digits, before);
        assert_eq!(decode_canonical_in_place(&mut digits), Err(error));
        assert_eq!(digits, before);
    }
    let mut digits = *b"000F";
    let error = HexError::InvalidDigit {
        offset: 3,
        byte: b'F',
    };
    assert_eq!(decoded_bytes_canonical("000F").err(), Some(error));
    assert_eq!(decode_canonical_in_place(&mut digits), Err(error));
    assert_eq!(&digits, b"000F");
    let mut odd = *b"g01";
    assert_eq!(
        decode_in_place(&mut odd),
        Err(HexError::OddLength { len: 3 })
    );
    assert_eq!(&odd, b"g01");
}

/// No sign, prefix, white space or separator is part of either lexical space.
#[test]
fn readers_refuse_signs_prefixes_and_white_space() {
    for (text, offset, byte) in [
        ("+1", 0, b'+'),
        ("-1", 0, b'-'),
        ("0x1f", 1, b'x'),
        (" 1f ", 0, b' '),
        ("1f\n0", 2, b'\n'),
        ("1f 2e0", 2, b' '),
        ("1f:2e0", 2, b':'),
    ] {
        let refusal = HexError::InvalidDigit { offset, byte };
        assert_eq!(any(text), Err(refusal), "{text:?}");
        assert_eq!(canonical(text), Err(refusal), "{text:?}");
        assert_eq!(refusal.offset(), offset);
    }
    assert_eq!(any("1f2e"), Ok(vec![0x1f, 0x2e]));
}

/// Lexical errors take precedence over capacity, and neither error writes
/// even a valid prefix. Exercise a full lane and a trailing partial lane.
#[test]
fn a_refused_read_writes_nothing() {
    let g = |offset| HexError::InvalidDigit { offset, byte: b'G' };
    for (text, expected) in [
        ("00112233445566ffGG", g(16)),
        ("00112233445566G0GG", g(14)),
        ("G01", HexError::OddLength { len: 3 }),
    ] {
        for available in [1, 9] {
            let mut out = [0xa5; 9];
            assert_eq!(decode_to_slice(text, &mut out[..available]), Err(expected));
            assert_eq!(out, [0xa5; 9]);
        }
    }
    let upper = "00112233445566ffAB";
    let mut out = [0xa5; 10];
    assert_eq!(
        decode_canonical_to_slice(upper, &mut out),
        Err(HexError::InvalidDigit {
            offset: 16,
            byte: b'A'
        })
    );
    let short = HexError::OutputTooShort {
        needed: 9,
        available: 8,
    };
    assert_eq!(decode_to_slice(upper, &mut out[..8]), Err(short));
    assert_eq!(short.offset(), 8);
    assert_eq!(out, [0xa5; 10]);
    assert_eq!(decode_to_slice(upper, &mut out), Ok(9));
    assert_eq!(
        out,
        [0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0xff, 0xab, 0xa5]
    );
}

/// RFC 4648 §10's BASE16 vectors, which the RFC prints in upper case.
#[test]
fn rfc_4648_base16_vectors() {
    for (input, expected) in [
        ("", ""),
        ("f", "66"),
        ("fo", "666F"),
        ("foo", "666F6F"),
        ("foob", "666F6F62"),
        ("fooba", "666F6F6261"),
        ("foobar", "666F6F626172"),
    ] {
        let bytes = input.as_bytes();
        assert_eq!(Upper(bytes).to_string(), expected);
        assert_eq!(Lower(bytes).to_string(), expected.to_ascii_lowercase());
        assert_eq!(any(expected).as_deref(), Ok(bytes));
        for backend in HexBackend::all_available() {
            assert_eq!(
                on(backend, bytes, true).as_deref(),
                Some(expected.as_bytes()),
                "{input:?} on {}",
                backend.name()
            );
        }
    }
}

/// No character is lost or repeated at the length switch or across the
/// 128-byte rendering chunk.
#[test]
fn inputs_across_the_length_switch_and_chunk_seams_render_whole() {
    for len in [
        SHORT_MAX - 1,
        SHORT_MAX,
        SHORT_MAX + 1,
        127,
        128,
        129,
        255,
        256,
        257,
        1000,
        4096 + 7,
    ] {
        let data = sample(len, 11);
        let (lower, upper) = (digits(&data, false), digits(&data, true));
        assert_eq!(Lower(&data).to_string(), lower, "length {len}");
        assert_eq!(Upper(&data).to_string(), upper, "length {len}");
        let mut out = vec![0; 2 * len];
        assert_eq!(encode_to_slice(&data, &mut out), Ok(lower.as_str()));
        assert_eq!(encode_upper_to_slice(&data, &mut out), Ok(upper.as_str()));
        assert_eq!(any(&upper).as_ref(), Ok(&data), "length {len}");
        assert_eq!(canonical(&lower), Ok(data), "length {len}");
    }
}

/// Width, fill, alignment and precision act on the characters as they do on
/// the same text as a `str`, including across chunk seams, in both cases.
#[test]
fn formatter_options_match_str() {
    for len in [0, 1, 3, 32, 200] {
        let data = sample(len, 7);
        let renderings: [&dyn core::fmt::Display; 2] = [&Lower(&data), &Upper(&data)];
        for (rendered, upper) in renderings.into_iter().zip([false, true]) {
            let text = digits(&data, upper);
            assert_eq!(format!("{rendered:>70}"), format!("{text:>70}"));
            assert_eq!(format!("{rendered:<70}"), format!("{text:<70}"));
            assert_eq!(format!("{rendered:*^71}"), format!("{text:*^71}"));
            assert_eq!(format!("{rendered:70}"), format!("{text:70}"));
            assert_eq!(format!("{rendered:.5}"), format!("{text:.5}"));
            assert_eq!(format!("{rendered:.300}"), format!("{text:.300}"));
            assert_eq!(format!("{rendered:-^9.3}"), format!("{text:-^9.3}"));
            assert_eq!(format!("{rendered:.0}"), "");
        }
    }
}

/// The exactly sized neighbour and a longer buffer are written, and nothing
/// past the rendering.
#[test]
fn a_short_output_is_refused_beside_the_exact_one() {
    let data = sample(40, 3);
    for available in [0, 1, 79] {
        let mut out = vec![0xaa; available];
        let refusal = HexError::OutputTooShort {
            needed: 80,
            available,
        };
        assert_eq!(encode_to_slice(&data, &mut out), Err(refusal));
        assert_eq!(encode_upper_to_slice(&data, &mut out), Err(refusal));
        assert_eq!(refusal.offset(), available);
        assert!(out.iter().all(|&b| b == 0xaa), "nothing written");
    }
    let mut exact = [0; 80];
    assert_eq!(
        encode_to_slice(&data, &mut exact),
        Ok(digits(&data, false).as_str())
    );
    let mut longer = [0xaa; 83];
    assert_eq!(
        encode_upper_to_slice(&data, &mut longer),
        Ok(digits(&data, true).as_str())
    );
    assert_eq!(&longer[80..], &[0xaa; 3]);
}

#[test]
fn a_path_refuses_an_output_of_another_size() {
    let data = sample(40, 3);
    for backend in HexBackend::all_available() {
        for wrong in [79, 81, 0] {
            let mut out = vec![0xaa; wrong];
            assert_eq!(backend.encode(&data, &mut out), None, "{wrong} bytes");
            assert_eq!(backend.encode_upper(&data, &mut out), None, "{wrong} bytes");
            assert!(out.iter().all(|&b| b == 0xaa), "nothing written");
        }
    }
}

/// Every available path beside the portable one, at every length up to 257
/// and every offset of the input and the output into their buffers.
#[test]
fn every_path_matches_the_portable_one() {
    const LONGEST: usize = 257;
    let source = sample(LONGEST + 32, 5);
    let mut buffer = [0; 2 * LONGEST + 32];
    for backend in HexBackend::all_available() {
        for encode in [HexBackend::encode, HexBackend::encode_upper] {
            for len in 0..=LONGEST {
                for from in 0..32 {
                    let data = &source[from..from + len];
                    let mut expected = vec![0; 2 * len];
                    assert_eq!(encode(HexBackend::Portable, data, &mut expected), Some(()));
                    for to in [from, (from + 5) % 32] {
                        buffer.fill(0);
                        let end = to + 2 * len;
                        assert_eq!(encode(backend, data, &mut buffer[to..end]), Some(()));
                        assert_eq!(
                            &buffer[to..end],
                            expected,
                            "{} at length {len}, from {from} to {to}",
                            backend.name()
                        );
                        assert!(buffer[..to].iter().all(|&b| b == 0));
                        assert!(buffer[end..].iter().all(|&b| b == 0));
                    }
                }
            }
        }
    }
}

/// The widest vector path that this build and processor can run is the
/// selected one, and the portable path where there is none.
#[test]
fn a_vector_path_is_selected_where_one_can_run() {
    let expected = if cfg!(target_arch = "x86_64") {
        #[cfg(all(target_arch = "x86_64", feature = "std"))]
        let (avx2, ssse3) = (
            std::is_x86_feature_detected!("avx2"),
            std::is_x86_feature_detected!("ssse3"),
        );
        #[cfg(not(all(target_arch = "x86_64", feature = "std")))]
        let (avx2, ssse3) = (
            cfg!(target_feature = "avx2"),
            cfg!(target_feature = "ssse3"),
        );
        if avx2 {
            HexBackend::X86Avx2
        } else if ssse3 {
            HexBackend::X86Ssse3
        } else {
            HexBackend::Portable
        }
    } else if cfg!(all(
        target_arch = "aarch64",
        target_endian = "little",
        target_feature = "neon"
    )) {
        HexBackend::Aarch64Neon
    } else {
        HexBackend::Portable
    };
    assert_eq!(HexBackend::selected(), expected);
    assert_eq!(HexBackend::ALL.last(), Some(&HexBackend::Portable));
    assert!(HexBackend::Portable.is_available());
}

#[test]
fn parse_u32_reads_leading_zeros_and_refuses_overflow_and_signs() {
    for (text, expected) in [
        ("1F431", Some(0x1_f431)),
        ("000000000041", Some(0x41)),
        ("ffffffff", Some(u32::MAX)),
        ("100000000", None),
        ("+41", None),
        ("4 1", None),
        ("", None),
    ] {
        assert_eq!(parse_u32(text.as_bytes()), expected, "{text:?}");
    }
}

#[test]
fn digest32_renders_and_reads_its_canonical_form() {
    let bytes: [u8; 32] = core::array::from_fn(|at| at.wrapping_mul(37).to_le_bytes()[0]);
    let digest = Digest32::new(bytes);
    let text = digits(&bytes, false);
    assert_eq!(digest.to_string(), text);
    assert_eq!(format!("{digest:?}"), format!("Digest32({text})"));
    assert_eq!(format!("{digest:.6}"), format!("{text:.6}"));
    assert_eq!(Digest32::from_hex(&text), Some(digest));
    assert_eq!(Digest32::from_hex(&text.to_ascii_uppercase()), None);
    assert_eq!(Digest32::from_hex(&text.repeat(2)), None);
    assert_eq!(digest.as_bytes(), &bytes);
    assert_eq!(<[u8; 32]>::from(digest), bytes);
    assert_eq!(Digest32::from(bytes), digest);
    assert_eq!(digest.as_ref(), bytes.as_slice());
    assert_eq!(Digest32::default().to_string(), "0".repeat(64));
    assert!(Digest32::new([0; 32]) < Digest32::new([1; 32]));
}

#[test]
fn a_refusal_names_what_is_wrong() {
    let invalid = |byte, offset| HexError::InvalidDigit { offset, byte }.to_string();
    assert_eq!(
        HexError::OddLength { len: 3 }.to_string(),
        "hex text of 3 bytes has an odd number of digits"
    );
    assert_eq!(invalid(b'g', 4), "`g` at byte 4 is not a hex digit");
    assert_eq!(
        invalid(b'\n', 0),
        "byte 0x0a at offset 0 is not a hex digit"
    );
    assert_eq!(
        HexError::OutputTooShort {
            needed: 4,
            available: 2
        }
        .to_string(),
        "a result of 4 bytes does not fit in 2"
    );
}

/// Splitting a pair or an invalid digit across reads keeps absolute offsets.
#[test]
fn chunks_keep_pairs_and_absolute_offsets() {
    use thin_rust_hex::HexDecoder;
    for input in ["", "01aBCdef", "0123456789abcdefG0", "abc", "0é0"] {
        let expected = any(input);
        let read_parts = |a: &[u8], b: &[u8]| {
            let mut decoder = HexDecoder::new();
            let mut out = vec![0; input.len() / 2];
            let first = decoder.feed(a, &mut out)?;
            decoder.feed(b, &mut out[first..])?;
            decoder.finish()?;
            Ok(out)
        };
        for split in 0..=input.len() {
            let (a, b) = input.as_bytes().split_at(split);
            assert_eq!(read_parts(a, b), expected, "split at {split}");
        }
    }
    let mut decoder = HexDecoder::canonical();
    let mut out = [9; 2];
    assert_eq!(decoder.feed(b"a", &mut out), Ok(0));
    assert_eq!(
        decoder.feed(b"bC0", &mut out),
        Err(HexError::InvalidDigit {
            offset: 2,
            byte: b'C'
        })
    );
    assert!(matches!(
        decoder.feed(b"bc0", &mut out[..1]),
        Err(HexError::OutputTooShort { needed: 2, .. })
    ));
    assert_eq!(out, [9; 2]);
    assert_eq!(decoder.feed(b"bc0", &mut out), Ok(2));
    assert_eq!(out, [0xab, 0xc0]);
}
