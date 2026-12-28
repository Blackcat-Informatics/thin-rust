// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Frame boundaries, entropy coding, late refusal and incremental progress.
#![forbid(unsafe_code)]
use core::fmt::Write as _;
use thin_rust_zstd::{
    Backend, DecodeLimits, Decoder, Dictionary, Encoder, EncoderOptions, ErrorKind, FrameHeader,
    Frames, Profile, Status, Trainer, compress, compress_bound, decompress, decompress_into,
};

// zstd CLI 1.6.0, -cq -5, with the original log data constructed below on stdin.
const LOG: &[u8] = &[
    40, 181, 47, 253, 4, 88, 45, 6, 0, 210, 202, 26, 23, 160, 21, 38, 29, 216, 33, 155, 21, 150,
    88, 85, 143, 32, 132, 144, 189, 101, 146, 209, 174, 232, 190, 2, 193, 165, 19, 2, 72, 98, 12,
    229, 218, 115, 221, 92, 105, 215, 250, 90, 94, 79, 54, 143, 93, 103, 215, 236, 183, 89, 118,
    165, 222, 211, 191, 78, 235, 117, 217, 42, 71, 147, 103, 214, 205, 118, 254, 100, 205, 66, 61,
    100, 143, 201, 148, 40, 145, 231, 162, 249, 208, 17, 25, 43, 94, 107, 253, 67, 178, 16, 71, 17,
    148, 16, 64, 18, 99, 40, 85, 134, 0, 0, 163, 84, 33, 142, 34, 99, 168, 33, 168, 219, 253, 207,
    160, 163, 130, 14, 16, 26, 146, 218, 26, 125, 114, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81,
    81, 81, 129, 185, 10, 114, 59, 226, 20, 128, 107, 223, 192, 221, 108, 15, 108, 227, 186, 80,
    107, 211, 0, 221, 156, 71, 93, 179, 36, 229, 102, 76, 136, 126, 66, 212, 246, 132, 168, 221, 9,
    81, 155, 19, 129, 119, 28, 232, 129, 30, 44, 61, 195, 193, 136, 234, 87, 1, 4, 63, 98, 176,
];
const LIMITS: DecodeLimits = DecodeLimits::http(847);

#[test]
fn reference_entropy_survives_fragmented_input_and_output() -> Result<(), Box<dyn std::error::Error>>
{
    let mut expected = String::new();
    for i in 0..36 {
        writeln!(expected, "log/{}/name/{i}/entry {}", i % 4, i * 17)?;
    }
    let mut decoder = Decoder::new(LIMITS);
    let mut actual = Vec::new();
    for (i, b) in LOG.iter().enumerate() {
        let mut input = core::slice::from_ref(b);
        loop {
            let mut buf = [0; 7];
            let p = decoder.feed(input, &mut buf)?;
            input = &input[p.consumed..];
            actual.extend_from_slice(&buf[..p.written]);
            if p.status != Status::Output {
                assert_eq!(input, b"");
                break;
            }
        }
        if i + 1 < LOG.len() {
            assert_eq!(decoder.finish().unwrap_err().kind, ErrorKind::Truncated);
        }
    }
    decoder.finish()?;
    assert_eq!(actual, expected.as_bytes());
    Ok(())
}

#[test]
fn limits_corruption_and_framing_are_distinct() -> Result<(), Box<dyn std::error::Error>> {
    let mut stream = vec![0x5f, 0x2a, 0x4d, 0x18, 2, 0, 0, 0, 7, 9];
    stream.extend_from_slice(LOG);
    stream.extend_from_slice(LOG);
    let frames = Frames::new(&stream, LIMITS).collect::<Result<Vec<_>, _>>()?;
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].header.skip, Some(2));
    assert_eq!(frames[2].bytes, LOG);
    let exact = DecodeLimits::http(1694);
    assert_eq!(decompress(&stream, exact)?.len(), 1694);
    assert_eq!(
        decompress(&stream, LIMITS).unwrap_err().kind,
        ErrorKind::Output(847)
    );
    let tiny = DecodeLimits {
        window: 1024,
        ..LIMITS
    };
    assert_eq!(
        FrameHeader::parse(LOG, tiny).unwrap_err().kind,
        ErrorKind::Window(1024)
    );
    let last = stream.len() - 1;
    stream[last] ^= 1;
    let mut dest = b"keep".to_vec();
    let err = decompress_into(&stream, &mut dest, exact).unwrap_err();
    assert_eq!(
        (err.kind, err.offset),
        (ErrorKind::Checksum, (last - 3) as u64)
    );
    assert_eq!(&dest, b"keep");
    for (i, flag, kind) in [(4, 8, ErrorKind::Header), (6, 2, ErrorKind::Block)] {
        let mut raw = LOG.to_vec();
        raw[i] |= flag;
        assert_eq!(decompress(&raw, LIMITS).unwrap_err().kind, kind);
    }
    let mut bad = LOG.to_vec();
    bad[LOG.len() - 5] = 0;
    assert_eq!(
        decompress(&bad, LIMITS).unwrap_err().kind,
        ErrorKind::Entropy
    );
    assert_eq!(
        decompress(&[], LIMITS).unwrap_err().kind,
        ErrorKind::Truncated
    );
    Ok(())
}

#[test]
fn independent_frames_and_cpu_paths_preserve_wire_bytes() -> Result<(), Box<dyn std::error::Error>>
{
    let pattern = (0..257)
        .map(|n| u8::try_from(n % 251).unwrap_or_default())
        .collect::<Vec<_>>();
    let data = pattern.repeat(23);
    for profile in [Profile::StableV1, Profile::Optimized] {
        let options = EncoderOptions {
            profile,
            window_log: 10,
            unit_size: Some(2304),
            backend: Some(Backend::Portable),
            ..EncoderOptions::default()
        };
        let reference = compress(&data, options)?;
        assert!(reference.len() <= compress_bound(data.len(), options).ok_or("bound")?);
        let limits = DecodeLimits {
            window: 1024,
            output: data.len() as u64,
        };
        let mut parts = Frames::new(&reference, limits);
        for expected in data.chunks(2304) {
            let f = parts.next().ok_or("missing frame")??;
            assert_eq!(decompress(f.bytes, limits)?, expected);
        }
        assert!(parts.next().is_none());
        for backend in Backend::available() {
            let mut encoder = Encoder::new(EncoderOptions {
                backend: Some(backend),
                ..options
            })?;
            let mut out = Vec::new();
            for part in data.chunks(128) {
                encoder.write(part, &mut out)?;
            }
            encoder.finish(&mut out)?;
            assert_eq!(reference, out);
            assert_eq!(encoder.finish(&mut out).unwrap_err().kind, ErrorKind::State);
        }
    }
    Ok(())
}
#[test]
fn dictionary_history_is_required_and_reusable() -> Result<(), Box<dyn std::error::Error>> {
    let trainer = Trainer {
        id: 108_514,
        capacity: 512,
    };
    let samples = [
        b"recurring record type and field names".as_slice(),
        b"other recurring record type",
    ];
    let table = trainer.train(&samples)?;
    let payload = b"recurring record type and field names, new data";
    let different = Trainer {
        id: 108_515,
        ..trainer
    }
    .create(samples[0])?;
    let wrong = Dictionary::Formatted(&different).prepare()?;
    for form in [Dictionary::Raw(samples[0]), Dictionary::Formatted(&table)] {
        let d = form.prepare()?;
        let mut enc = Encoder::new(EncoderOptions::default())?;
        enc.set_dictionary(&d)?;
        let mut buf = Vec::new();
        enc.compress_into(payload, &mut buf)?;
        assert!(buf.len() < payload.len());
        let mut dec = Decoder::new(LIMITS);
        let mut out = Vec::new();
        if d.id() != 0 {
            dec.set_dictionary(&wrong)?;
            assert_eq!(
                dec.decompress_into(&buf, &mut out).unwrap_err().kind,
                ErrorKind::Dictionary
            );
            dec.reset();
        }
        dec.set_dictionary(&d)?;
        dec.decompress_into(&buf, &mut out)?;
        assert_eq!(out, payload);
    }
    Ok(())
}
#[cfg(feature = "std")]
#[test]
fn adapters_finish_and_propagate_late_failure() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{Read as _, Write as _};
    use thin_rust_zstd::{Reader, Writer};
    let mut writer = Writer::new(Vec::new(), Encoder::new(EncoderOptions::default())?);
    writer.write_all(b"hel")?;
    writer.flush()?;
    writer.write_all(b"lo")?;
    let mut bytes = writer.finish()?;
    assert_eq!(Frames::new(&bytes, LIMITS).count(), 2);
    let mut read = Vec::new();
    Reader::new(bytes.as_slice(), Decoder::new(LIMITS)).read_to_end(&mut read)?;
    assert_eq!(read, b"hello");
    bytes.pop();
    let err = Reader::new(bytes.as_slice(), Decoder::new(LIMITS))
        .read_to_end(&mut Vec::new())
        .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::UnexpectedEof);
    Ok(())
}

#[test]
fn a_single_symbol_needs_rle_mode() {
    let invalid = [
        0x28, 0xb5, 0x2f, 0xfd, 0, 0, 8, 0, 0, 97, 0x45, 0, 0, 0, 1, 0x94, 0xf0, 3, 2, 0, 0x80,
    ];
    assert_eq!(
        decompress(&invalid, LIMITS).unwrap_err().kind,
        ErrorKind::Entropy
    );
    assert_eq!(
        Dictionary::Raw(b"short").prepare().unwrap_err().kind,
        ErrorKind::Dictionary
    );
}

#[test]
fn a_skipped_prefix_cannot_be_used_as_history() {
    let mut data = b"prefix".to_vec();
    let invalid = [
        0x28, 0xb5, 0x2f, 0xfd, 0, 0, 0x3d, 0, 0, 0, 1, 0x54, 0, 2, 0, 4,
    ];
    assert_eq!(
        decompress_into(&invalid, &mut data, LIMITS)
            .unwrap_err()
            .kind,
        ErrorKind::Sequence
    );
    assert_eq!(data, b"prefix");

    // Even with space for both fixed-size copies, the 64 bytes already in
    // the destination cannot satisfy a distance of 64 in a fresh frame.
    let mut data = Vec::with_capacity(256);
    data.resize(64, 42);
    let invalid = [
        0x28, 0xb5, 0x2f, 0xfd, 0, 0, 0x7d, 0, 0, 0x40, 1, 2, 3, 4, 5, 6, 7, 8, 1, 0x54, 0, 6, 0,
        0x43,
    ];
    assert_eq!(
        decompress_into(&invalid, &mut data, LIMITS)
            .unwrap_err()
            .kind,
        ErrorKind::Sequence
    );
    assert_eq!(data, [42; 64]);
}
