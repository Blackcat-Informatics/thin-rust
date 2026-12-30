// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage promises for structural inspection and warmed streaming calls.
#![forbid(unsafe_code)]
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_zstd::{
    Backend, DecodeLimits, Decoder, Dictionary, Encoder, EncoderOptions, Frames, Trainer,
    compress_bound,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn prepared_streams_and_inspection_do_not_grow() -> Result<(), Box<dyn std::error::Error>> {
    let options = EncoderOptions {
        window_log: 14,
        ..EncoderOptions::default()
    };
    let mut data = Vec::new();
    for i in 0..2600u32 {
        data.extend_from_slice(b"sensor");
        data.extend_from_slice(&i.to_le_bytes());
    }
    let mut packed = Vec::with_capacity(compress_bound(data.len(), options).ok_or("overflow")?);
    let mut plain = Vec::with_capacity(data.len());
    let limits = DecodeLimits {
        window: 16384,
        output: data.len() as u64,
    };
    let trainer = Trainer {
        id: 68_000,
        capacity: 512,
    };
    let window = CurrentThreadWindow::open();
    let bytes = trainer.train(&[&data[..128]])?;
    // The dictionary, the frequency histogram and the candidate list.
    assert_eq!(window.close().allocations, 3);
    let window = CurrentThreadWindow::open();
    let wrapped = trainer.create(&data[..128])?;
    assert_eq!(window.close().allocations, 1);
    assert!(wrapped.ends_with(&data[..128]));
    let window = CurrentThreadWindow::open();
    let d = Dictionary::Formatted(&bytes).prepare()?;
    let mut encoder = Encoder::new(options)?;
    let mut decoder = Decoder::new(limits);
    encoder.set_dictionary(&d)?;
    decoder.set_dictionary(&d)?;
    assert_eq!(window.close().allocations, 0);
    let window = CurrentThreadWindow::open();
    encoder.prepare()?;
    decoder.prepare(16384)?;
    let storage = window.close_detailed();
    assert_eq!(storage.reallocations, 0);
    assert_eq!(
        storage.measurement.requested_bytes,
        (encoder.workspace_bytes() + decoder.workspace_bytes()) as u64
    );
    // A default search needs no link per byte or dictionary-sized entropy scratch.
    assert!(encoder.workspace_bytes() < 320 * 1024);
    let window = CurrentThreadWindow::open();
    encoder.compress_into(&data, &mut packed)?;
    let f = Frames::new(&packed, limits)
        .next()
        .ok_or("frame missing")??;
    assert_eq!(f.header.dictionary_id, trainer.id);
    decoder.decompress_into(f.bytes, &mut plain)?;
    assert_eq!(plain, data);
    assert_eq!(window.close().allocations, 0);
    let mut streamed = Vec::with_capacity(packed.capacity());
    let mut staging = Vec::with_capacity(compress_bound(16384, options).ok_or("overflow")?);
    let window = CurrentThreadWindow::open();
    encoder.reset();
    for piece in data.chunks(257) {
        encoder.write(piece, &mut streamed)?;
    }
    encoder.finish(&mut streamed)?;
    assert_eq!(streamed, packed);
    encoder.reset();
    streamed.clear();
    let mut deliver = |bytes: &[u8]| {
        streamed.extend_from_slice(bytes);
        Ok::<(), thin_rust_zstd::Error>(())
    };
    for piece in data.chunks(257) {
        encoder.write_to(piece, &mut staging, &mut deliver)?;
    }
    encoder.finish_to(&mut staging, &mut deliver)?;
    assert_eq!(streamed, packed);
    decoder.reset();
    let progress = decoder.feed(&packed, &mut plain)?;
    decoder.finish()?;
    assert_eq!(progress.written, data.len());
    assert!(Backend::selected().is_available());
    assert_eq!(window.close().allocations, 0);
    assert_eq!(plain, data);
    Ok(())
}

#[test]
fn prepared_table_search_reuses_storage_across_frames() -> Result<(), Box<dyn std::error::Error>> {
    let options = EncoderOptions {
        level: 22,
        window_log: 12,
        unit_size: Some(16384),
        ..EncoderOptions::default()
    };
    let dictionary = Trainer {
        id: 88_888,
        capacity: 512,
    }
    .create(b"repeated sensor data")?;
    let dict = Dictionary::Formatted(&dictionary).prepare()?;
    let mut enc = Encoder::new(options)?;
    enc.set_dictionary(&dict)?;
    let mut data = Vec::new();
    for i in 0..512u32 {
        data.extend_from_slice(b"temp");
        data.extend_from_slice(&i.to_le_bytes());
    }
    let block = data.clone();
    data.extend_from_slice(&b"abc!".repeat(1024));
    data.extend_from_slice(&[7; 4096]);
    data.extend_from_slice(&block);
    data.extend_from_within(..);
    let mut out = Vec::with_capacity(compress_bound(data.len(), options).ok_or("bound")?);
    let mut split = Vec::with_capacity(out.capacity());
    let window = CurrentThreadWindow::open();
    enc.prepare()?;
    assert_eq!(window.close().requested_bytes, enc.workspace_bytes() as u64);
    let window = CurrentThreadWindow::open();
    enc.compress_into(&data, &mut out)?;
    enc.reset();
    for piece in data.chunks(211) {
        enc.write(piece, &mut split)?;
    }
    enc.finish(&mut split)?;
    assert_eq!(window.close().allocations, 0);
    assert_eq!(split, out);
    let mut dec = Decoder::new(DecodeLimits::http(data.len() as u64));
    dec.set_dictionary(&dict)?;
    let mut plain = Vec::new();
    dec.decompress_into(&out, &mut plain)?;
    assert_eq!(plain, data);
    Ok(())
}
