// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Sink delivery: the bytes of the vector encoder for every split, one block
//! per call, and a refusing sink that stops the stream until reset.

#![forbid(unsafe_code)]

use thin_rust_zstd::{
    DecodeLimits, Decoder, Dictionary, Encoder, EncoderOptions, ErrorKind, PreparedDictionary,
    Profile, SinkError, Trainer, compress_bound,
};

type Failure = Box<dyn std::error::Error>;

/// A 16 KiB window makes blocks of 16 KiB.
const WINDOW_LOG: u8 = 14;
const BLOCK: usize = 1 << WINDOW_LOG;

/// Repeated text, then pseudo-random bytes that do not compress.
fn sample(len: usize) -> Vec<u8> {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    (0..len)
        .map(|i| {
            if i < len / 2 {
                b"the quick brown fox "[i % 20]
            } else {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed.to_le_bytes()[3]
            }
        })
        .collect()
}

fn encoder<'a>(
    options: EncoderOptions,
    dictionary: Option<&'a PreparedDictionary<'a>>,
) -> Result<Encoder<'a>, Failure> {
    let mut encoder = Encoder::new(options)?;
    if let Some(dictionary) = dictionary {
        encoder.set_dictionary(dictionary)?;
    }
    Ok(encoder)
}

/// Encode `parts` through both paths, with a frame flush after each part when
/// `flush` is set, and return the common output.
fn both(
    parts: &[&[u8]],
    flush: bool,
    options: EncoderOptions,
    dictionary: Option<&PreparedDictionary<'_>>,
) -> Result<Vec<u8>, Failure> {
    let mut vector = encoder(options, dictionary)?;
    let mut expected = Vec::new();
    for part in parts {
        vector.write(part, &mut expected)?;
        if flush {
            vector.flush_frame(&mut expected)?;
        }
    }
    vector.finish(&mut expected)?;

    let block = BLOCK.min(options.unit_size.unwrap_or(BLOCK));
    let bound = compress_bound(block, options).ok_or("bound")?;
    let mut staging = b"stale".to_vec();
    let mut delivered = Vec::new();
    let mut sink = |bytes: &[u8]| {
        assert!(!bytes.is_empty() && bytes.len() <= bound, "{}", bytes.len());
        delivered.extend_from_slice(bytes);
        Ok::<(), thin_rust_zstd::Error>(())
    };
    let mut streaming = encoder(options, dictionary)?;
    for part in parts {
        streaming.write_to(part, &mut staging, &mut sink)?;
        if flush {
            streaming.flush_frame_to(&mut staging, &mut sink)?;
        }
    }
    streaming.finish_to(&mut staging, &mut sink)?;
    assert_eq!(staging, [] as [u8; 0]);
    assert!(delivered == expected, "{options:?} flush={flush}");
    Ok(delivered)
}

#[test]
fn delivered_bytes_equal_the_vector_output() -> Result<(), Failure> {
    let input = sample(40_000);
    let formatted = Trainer {
        id: 77_777,
        capacity: 512,
    }
    .create(&input[..256])?;
    let prepared = Dictionary::Formatted(&formatted).prepare()?;
    for profile in [Profile::Optimized, Profile::StableV1] {
        for checksum in [false, true] {
            // A unit just over a block ends a frame right after a full block.
            for unit_size in [None, Some(BLOCK + 1), Some(25_000), Some(700)] {
                for dictionary in [None, Some(&prepared)] {
                    let options = EncoderOptions {
                        profile,
                        checksum,
                        unit_size,
                        window_log: WINDOW_LOG,
                        ..EncoderOptions::default()
                    };
                    for len in [0, 1, BLOCK, 2 * BLOCK, input.len()] {
                        let input = &input[..len];
                        let (head, tail) = input.split_at(len / 3);
                        for (parts, flush) in [
                            (vec![input], false),
                            (vec![head, &[], tail], false),
                            (vec![head, &[], tail], true),
                            (input.chunks(BLOCK - 7).collect(), false),
                        ] {
                            let packed = both(&parts, flush, options, dictionary)?;
                            let mut decoder = Decoder::new(DecodeLimits::http(len as u64));
                            if let Some(dictionary) = dictionary {
                                decoder.set_dictionary(dictionary)?;
                            }
                            let mut plain = Vec::new();
                            decoder.decompress_into(&packed, &mut plain)?;
                            assert!(plain == input, "{options:?} len={len}");
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
struct Full;

#[test]
fn staging_is_empty_after_every_return_and_a_flush_can_be_refused() -> Result<(), Failure> {
    let mut encoder = Encoder::new(EncoderOptions::default())?;
    let accept = |_: &[u8]| Ok::<(), Full>(());
    let mut staging = b"stale".to_vec();
    assert_eq!(encoder.write_to(&[], &mut staging, accept), Ok(()));
    assert_eq!(staging, [] as [u8; 0]);
    assert_eq!(encoder.write_to(b"text", &mut staging, accept), Ok(()));
    let refused = encoder.flush_frame_to(&mut staging, |_| Err(Full));
    assert_eq!(refused, Err(SinkError::Sink(Full)));
    staging.extend_from_slice(b"stale");
    let stopped = encoder.write_to(b"more", &mut staging, accept);
    assert!(matches!(stopped, Err(SinkError::Codec(e)) if e.kind == ErrorKind::State));
    assert_eq!(staging, [] as [u8; 0]);
    Ok(())
}

/// Encode `input` into a sink with room for `room` bytes. Returns the result,
/// the accepted bytes and the number of calls after the refusal.
fn limited(
    encoder: &mut Encoder<'_>,
    input: &[u8],
    room: usize,
) -> (Result<(), SinkError<Full>>, Vec<u8>, usize) {
    let mut staging = Vec::new();
    let mut accepted = Vec::new();
    let mut refused = false;
    let mut late = 0;
    let mut sink = |bytes: &[u8]| {
        late += usize::from(refused);
        if accepted.len() + bytes.len() > room {
            refused = true;
            return Err(Full);
        }
        accepted.extend_from_slice(bytes);
        Ok(())
    };
    let result = encoder
        .write_to(input, &mut staging, &mut sink)
        .and_then(|()| encoder.finish_to(&mut staging, &mut sink));
    (result, accepted, late)
}

#[test]
fn a_refusing_sink_stops_the_stream_until_reset() -> Result<(), Failure> {
    let input = sample(3 * BLOCK);
    let options = EncoderOptions {
        window_log: WINDOW_LOG,
        ..EncoderOptions::default()
    };
    let mut encoder = Encoder::new(options)?;
    let (result, reference, _) = limited(&mut encoder, &input, usize::MAX);
    assert_eq!(result, Ok(()));
    let end = reference.len();
    // Run out of room in the frame header, the first payload, a middle block,
    // the final block and the checksum.
    for room in [0, 5, 20, end / 2, end - 5, end - 1] {
        encoder.reset();
        let (result, accepted, late) = limited(&mut encoder, &input, room);
        assert_eq!(result, Err(SinkError::Sink(Full)), "room {room}");
        assert_eq!(late, 0, "room {room}");
        assert!(reference.starts_with(&accepted), "room {room}");

        let mut out = Vec::new();
        let state = |e: thin_rust_zstd::Error| e.kind == ErrorKind::State;
        assert!(encoder.write(b"more", &mut out).is_err_and(state));
        assert!(encoder.flush_frame(&mut out).is_err_and(state));
        assert!(encoder.finish(&mut out).is_err_and(state));
        assert_eq!(out, [] as [u8; 0]);
        let (again, accepted, _) = limited(&mut encoder, &input, usize::MAX);
        assert!(matches!(again, Err(SinkError::Codec(e)) if state(e)));
        assert_eq!(accepted, [] as [u8; 0]);

        encoder.reset();
        let (result, recovered, _) = limited(&mut encoder, &input, usize::MAX);
        assert_eq!(result, Ok(()));
        assert!(recovered == reference, "reuse after room {room}");
    }
    Ok(())
}
