// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What each public operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_deflate::{
    Deflater, ErrorKind, GzipDecoder, Inflater, Level, MemberStatus, Status, common_prefix_len,
    deflate, gzip, inflate,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// What `work` allocates. It keeps its results in variables of the caller.
fn cost(work: impl FnOnce()) -> Measurement {
    let window = CurrentThreadWindow::open();
    work();
    window.close()
}

const KIB: i64 = 1024;

/// Lines that differ in a counter.
fn lines(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 64);
    for n in 0.. {
        if out.len() >= len {
            break;
        }
        out.extend_from_slice(format!("<http://example.org/s{n}> \"v{n}\" .\n").as_bytes());
    }
    out.truncate(len);
    out
}

/// The bytes a decoder may hold.
fn decoder_bound() -> i64 {
    i64::try_from(Inflater::max_live_heap_bytes()).unwrap_or_default()
}

/// The bytes that a result holds.
fn held_by(out: &Vec<u8>) -> i64 {
    i64::try_from(out.capacity()).unwrap_or_default()
}

#[test]
fn an_encoder_allocates_when_it_is_made_and_its_heap_stays_bounded() {
    let data = lines(4 << 20);
    let mut out = Vec::with_capacity(data.len() + data.len() / 8);
    for level in [Level::NONE, Level::FASTEST, Level::DEFAULT, Level::BEST] {
        out.clear();
        let mut encoder = Deflater::new(level);
        encoder.write(&data[..1 << 20], &mut out);
        // The first megabyte exercises the buffers needed for these lines.
        let later = cost(|| {
            encoder.write(&data[1 << 20..], &mut out);
            encoder.sync_flush(&mut out);
            encoder.finish(&mut out);
        });
        assert_eq!(later.allocations, 0, "{level:?}: {later:?}");

        out.clear();
        let reused = cost(|| {
            gzip::append_member(&mut encoder, &data[..4096], &mut out).expect("finished stream");
            encoder.restart().expect("finished member");
            deflate::try_reserve(&mut out, 4096).expect("room for the stream");
            encoder.write(&data[..4096], &mut out);
            encoder.finish(&mut out);
        });
        assert_eq!(reused, Measurement::default());

        out.clear();
        let whole = cost(|| {
            let mut encoder = Deflater::new(level);
            encoder.write(&data, &mut out);
            encoder.finish(&mut out);
        });
        assert!(
            whole.peak_working_bytes
                <= i64::try_from(Deflater::max_live_heap_bytes(level)).expect("the buffers fit"),
            "{level:?}: {whole:?}"
        );
        assert_eq!(whole.retained_bytes, 0);
    }
}

#[test]
fn a_decoder_keeps_what_it_allocates_for_the_next_member() {
    let data = lines(1 << 20);
    let framed = gzip::compress(&data, Level::DEFAULT);
    let raw = &framed[10..framed.len() - 8];
    let mut out = Vec::with_capacity(data.len());

    let mut progress = None;
    let once = cost(|| progress = Inflater::new().feed_to_vec(raw, &mut out).ok());
    assert!(progress.is_some_and(|progress| progress.status == Status::StreamEnd));
    assert_eq!(out, data);
    assert!(once.peak_working_bytes <= decoder_bound(), "{once:?}");

    let mut decoder = GzipDecoder::new();
    out.clear();
    assert!(decoder.feed_to_vec(&framed, &mut out).is_ok());
    out.clear();
    let mut accepted = false;
    let again = cost(|| {
        accepted = framed
            .chunks(4099)
            .all(|part| decoder.feed_to_vec(part, &mut out).is_ok())
            && decoder.finish().is_ok();
    });
    assert!(accepted);
    assert_eq!((out == data, decoder.members()), (true, 2));
    assert_eq!(again.allocations, 0, "{again:?}");

    // The next file after a reset.
    out.clear();
    let next = cost(|| {
        decoder.reset();
        accepted = decoder.feed_to_vec(&framed, &mut out).is_ok() && decoder.finish().is_ok();
    });
    assert!(accepted);
    assert_eq!((out == data, decoder.members()), (true, 1));
    assert_eq!(next.allocations, 0, "{next:?}");

    // One member at a time, with a name that is counted and not kept.
    let mut named = framed.clone();
    named[3] = 1 << 3;
    named.splice(10..10, [b'n'; 3000].into_iter().chain([0]));
    out.clear();
    let mut stops = [None; 2];
    let stepped = cost(|| {
        decoder.reset();
        decoder.set_name_limit(3000);
        let mut taken = 0;
        for stop in &mut stops {
            let progress = decoder.feed_member_to_vec(&named[taken..], &mut out).ok();
            taken += progress.map_or(0, |progress| progress.consumed);
            *stop = progress.map(|progress| progress.status);
        }
        decoder.set_name_limit(2999);
        accepted = decoder.feed_member(&named, &mut []).is_ok();
    });
    assert!(matches!(stops[0], Some(MemberStatus::Header(header)) if header.has_name()));
    assert_eq!(stops[1], Some(MemberStatus::End));
    assert_eq!((out == data, accepted), (true, false));
    assert_eq!(stepped.allocations, 0, "{stepped:?}");
}

#[test]
fn a_whole_slice_goes_to_the_buffer_of_the_caller() {
    let data = lines(200_000);
    let limit = data.len() as u64;
    let raw = deflate::compress(&data, Level::DEFAULT);
    let mut out = Vec::with_capacity(data.len() + 3);
    out.extend_from_slice(b"pre");
    let start = out.as_ptr();
    let mut result = Ok(());
    let taken = cost(|| result = inflate::decompress_into(&raw, &mut out, limit));
    assert_eq!(result, Ok(()));
    assert_eq!((out.as_ptr(), &out[3..]), (start, data.as_slice()));
    assert!(taken.peak_working_bytes <= decoder_bound(), "{taken:?}");

    // A limit below the length allocates no room for more than the limit.
    let mut refused = Ok(Vec::new());
    let taken = cost(|| refused = inflate::decompress_with_limit(&raw, 1000));
    let limit = ErrorKind::LimitExceeded { limit: 1000 };
    assert_eq!(refused.map_err(|error| error.kind()), Err(limit));
    assert!(
        taken.peak_working_bytes <= decoder_bound() + 2048,
        "{taken:?}"
    );
}

/// The most times that a result of one megabyte is allocated anew: it at least
/// doubles each time.
const GROWTH: u64 = 8;

/// A whole slice needs no encoder buffer at level 0 and four at the others.
/// The rest is the result.
#[test]
fn compressing_a_slice_allocates_an_encoder_and_the_result() {
    let data = lines(1 << 20);
    for (level, buffers) in [
        (Level::NONE, 0),
        (Level::FASTEST, 4),
        (Level::DEFAULT, 4),
        (Level::BEST, 4),
    ] {
        for compress in [deflate::compress, gzip::compress] {
            let mut out = Vec::new();
            let short = cost(|| out = compress(b"short", level));
            assert_eq!(short.allocations, buffers + 1, "{level:?}: {short:?}");
            assert_eq!(short.retained_bytes, held_by(&out));

            let mut out = Vec::new();
            let long = cost(|| out = compress(&data, level));
            assert!(long.allocations <= buffers + GROWTH, "{level:?}: {long:?}");
            assert_eq!(long.retained_bytes, held_by(&out));
            // The old result and the new one, while it grows.
            let bound = 480 * KIB + 2 * held_by(&out);
            assert!(long.peak_working_bytes <= bound, "{level:?}: {long:?}");
        }
    }
}

/// The decoder has a window and at most five tables, and is freed. The rest is
/// the result, which a limit bounds.
#[test]
fn decompressing_a_slice_allocates_a_decoder_and_the_result() {
    let data = lines(1 << 20);
    let limit = data.len() as u64;
    let raw = deflate::compress(&data, Level::DEFAULT);
    let file = gzip::compress(&data, Level::DEFAULT);
    let whole: [(&dyn Fn() -> _, bool); 4] = [
        (&|| inflate::decompress(&raw), false),
        (&|| gzip::decompress(&file), false),
        (&|| inflate::decompress_with_limit(&raw, limit), true),
        (&|| gzip::decompress_with_limit(&file, limit), true),
    ];
    for (at, (decompress, limited)) in whole.into_iter().enumerate() {
        let mut result = Ok(Vec::new());
        let taken = cost(|| result = decompress());
        let Ok(out) = result else {
            unreachable!("the stream is valid")
        };
        assert_eq!(out, data);
        assert!(taken.allocations <= 6 + GROWTH, "{at}: {taken:?}");
        assert_eq!(taken.retained_bytes, held_by(&out));
        assert!(!limited || out.capacity() == data.len());
        let bound = decoder_bound() + 2 * held_by(&out);
        assert!(taken.peak_working_bytes <= bound, "{at}: {taken:?}");
    }
}

/// Each adapter allocates its buffers when it is made and while they reach
/// their full size, and then nothing more.
#[cfg(feature = "std")]
#[test]
fn the_adapters_allocate_their_buffers_once() {
    use std::io::{self, Read as _, Write as _};
    use thin_rust_deflate::{GzipReader, GzipWriter};

    let data = lines(4 << 20);
    let (first, rest) = data.split_at(1 << 20);
    let mut made = None;
    let new = cost(|| made = Some(GzipWriter::new(io::sink(), Level::DEFAULT)));
    let Some(mut writer) = made else {
        unreachable!("the writer was made")
    };
    // The encoder and the output that waits.
    assert_eq!(new.allocations, 4 + 1, "{new:?}");
    let warm = cost(|| assert!(writer.write_all(first).is_ok()));
    let held = new.retained_bytes + warm.retained_bytes;
    assert!(held <= 512 * KIB, "{new:?}, {warm:?}");
    let later = cost(|| {
        assert!(writer.write_all(rest).is_ok());
        assert!(writer.flush().is_ok());
        assert!(writer.finish().is_ok());
    });
    assert_eq!(later.allocations, 0, "{later:?}");
    assert_eq!(later.retained_bytes, -held);

    let file = gzip::compress(&data, Level::DEFAULT);
    let mut room = vec![0; data.len()];
    let mut made = None;
    let new = cost(|| made = Some(GzipReader::with_limit(file.as_slice(), 4 << 20)));
    let Some(mut reader) = made else {
        unreachable!("the reader was made")
    };
    // The window and the input buffer, then at most five tables.
    assert_eq!(new.allocations, 2, "{new:?}");
    let read = cost(|| assert!(reader.read_exact(&mut room).is_ok()));
    assert!(read.allocations <= 5, "{read:?}");
    let held = new.retained_bytes + read.retained_bytes;
    assert!(held <= decoder_bound() + 32 * KIB, "{new:?}, {read:?}");
    assert_eq!(room, data);
    let new = cost(|| drop(black_box(GzipReader::new(file.as_slice()))));
    assert_eq!(new.allocations, 2, "{new:?}");
}

#[test]
fn the_other_operations_allocate_nothing() {
    let bytes = lines(100);
    let taken = cost(|| {
        black_box((
            common_prefix_len(&bytes, &bytes[..99]),
            Inflater::max_live_heap_bytes(),
            Level::new(6),
        ));
    });
    assert_eq!(taken.allocations, 0);
    let refused = gzip::decompress(b"");
    let taken = cost(|| {
        black_box(
            refused
                .as_ref()
                .map_err(|error| (error.kind(), error.offset())),
        )
        .ok();
    });
    assert_eq!(taken.allocations, 0);
}

#[test]
fn reused_zlib_buffers_rollback_bad_frames_without_growing() {
    use thin_rust_deflate::{ZlibDecoder, zlib};
    let data = lines(12_000);
    let mut encoder = Deflater::try_new(Level::DEFAULT).expect("space for the encoder");
    let mut decoder = ZlibDecoder::default();
    let mut packed = Vec::with_capacity(zlib::compress_bound(data.len()).expect("small record"));
    let mut out = Vec::with_capacity(data.len() + 1);
    out.push(42);
    let limit = data.len() as u64;
    let frame = zlib::compress(&data, Level::DEFAULT);
    decoder
        .decompress_into(&frame, &mut out, limit)
        .expect("warm tables");
    out.truncate(1);
    let taken = cost(|| {
        for corrupt in [true, false] {
            packed.clear();
            zlib::append_stream(&mut encoder, &data, &mut packed).expect("independent stream");
            assert_eq!(packed, frame);
            if corrupt {
                let last = packed.len() - 1;
                packed[last] ^= 1;
                assert!(decoder.decompress_into(&packed, &mut out, limit).is_err());
                assert_eq!(out, [42]);
            } else {
                decoder
                    .decompress_into(&packed, &mut out, limit)
                    .expect("recover after checksum failure");
                assert_eq!(&out[1..], data);
            }
        }
    });
    assert_eq!(taken, Measurement::default());
}
