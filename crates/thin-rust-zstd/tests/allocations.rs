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
        window_log: 12,
        ..EncoderOptions::default()
    };
    let data = b"temperature,station,measurement\n".repeat(300);
    let mut packed = Vec::with_capacity(compress_bound(data.len(), options).ok_or("overflow")?);
    let mut plain = Vec::with_capacity(data.len());
    let limits = DecodeLimits {
        window: 4096,
        output: data.len() as u64,
    };
    let trainer = Trainer {
        id: 68_000,
        capacity: 512,
    };
    let bytes = trainer.train(&[&data[..128]])?;
    let window = CurrentThreadWindow::open();
    let d = Dictionary::Formatted(&bytes).prepare()?;
    let mut encoder = Encoder::new(options)?;
    let mut decoder = Decoder::new(limits);
    encoder.set_dictionary(&d)?;
    decoder.set_dictionary(&d)?;
    assert_eq!(window.close().allocations, 0);
    encoder.prepare()?;
    decoder.prepare(4096)?;
    let window = CurrentThreadWindow::open();
    encoder.compress_into(&data, &mut packed)?;
    let f = Frames::new(&packed, limits)
        .next()
        .ok_or("frame missing")??;
    assert_eq!(f.header.dictionary_id, trainer.id);
    decoder.decompress_into(f.bytes, &mut plain)?;
    assert!(Backend::selected().is_available());
    assert_eq!(window.close().allocations, 0);
    assert_eq!(plain, data);
    Ok(())
}
