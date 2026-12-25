// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What each public operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_deflate::{
    Deflater, ErrorKind, GzipDecoder, Inflater, Level, Status, common_prefix_len, deflate, gzip,
    inflate,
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

#[test]
fn an_encoder_allocates_when_it_is_made_and_its_heap_stays_bounded() {
    let data = lines(4 << 20);
    let mut out = Vec::with_capacity(data.len() + data.len() / 8);
    for level in [Level::NONE, Level::FASTEST, Level::DEFAULT, Level::BEST] {
        out.clear();
        let mut encoder = Deflater::new(level);
        encoder.write(&data[..1 << 20], &mut out);
        // Every buffer has its full size after the first megabyte.
        let later = cost(|| {
            encoder.write(&data[1 << 20..], &mut out);
            encoder.sync_flush(&mut out);
            encoder.finish(&mut out);
        });
        assert_eq!(later.allocations, 0, "{level:?}: {later:?}");

        out.clear();
        let whole = cost(|| {
            let mut encoder = Deflater::new(level);
            encoder.write(&data, &mut out);
            encoder.finish(&mut out);
        });
        assert!(
            whole.peak_working_bytes <= 480 * KIB,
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
