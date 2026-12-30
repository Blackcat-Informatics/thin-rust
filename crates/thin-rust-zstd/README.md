<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-zstd

A Zstandard codec for bytes in memory or in parts. The wire contract is
[RFC 8878](https://www.rfc-editor.org/rfc/rfc8878), with verified errata
[6441](https://www.rfc-editor.org/errata/eid6441),
[6442](https://www.rfc-editor.org/errata/eid6442) and
[7297](https://www.rfc-editor.org/errata/eid7297). The caller owns its input, selects a maximum window
and sets a cumulative output limit across the entire stream. Frame inspection
checks structure. Only decoding checks content and checksums.

The default encoder may improve between versions. StableV1 preserves
the output for identical input, options, dictionary and explicit boundaries.
A streaming caller treats bytes as provisional until finalization succeeds.

## Use

```rust
use thin_rust_zstd::{compress, decompress, DecodeLimits, EncoderOptions};
let data = b"many records with common prefixes".repeat(100);
let packed = compress(&data, EncoderOptions::default())?;
assert!(packed.len() < data.len());
assert_eq!(decompress(&packed, DecodeLimits::http(4096))?, data);
# Ok::<(), thin_rust_zstd::Error>(())
```

Use `Frames::new` to find the exact byte ranges of concatenated and skippable
frames. It sums declared sizes. A missing size contributes nothing to this
sum. Set independent input and output limits. For [HTTP content encoding](https://www.rfc-editor.org/rfc/rfc9659) use
`DecodeLimits::http` and keep the encoder window log at or below 23.

## Write

`compress_into` appends to a vector. Reserve `compress_bound` bytes of
additional capacity to avoid output growth. A level from −131072 through
22 selects the search effort. Zero means level 3. The default window log
is 20. Set `unit_size` for independently compressed records at fixed byte
boundaries. The last record can be shorter. The default includes a checksum.

For the optimized profile, level 4 compares sequence table modes,
level 7 adds several table sizes, level 13 prices table descriptions
during normalization and level 19 tries small changes to the frequencies.
These searches trade encoding time for smaller sequence sections.
See the [measurements](OPTIMIZATIONS.md#sequence-table-search).

Keep an `Encoder` for repeated calls. Use `write` and `finish` when the
length is unknown. Chunk boundaries do not change the result. Use
`flush_frame` to request an explicit boundary, and `reset` before reuse.
The `std` writer flushes a pending frame on `flush`. Finish it explicitly
to catch errors. Discard the stream on a failed write.

To forward a long stream without holding its output, use `write_to`,
`flush_frame_to` and `finish_to`. Each passes one encoded block at a time to
a fallible sink. The bytes match those of `write`, `flush_frame` and `finish`.

```rust
use thin_rust_zstd::{compress_bound, Encoder, EncoderOptions, SinkError};
#[derive(Debug, PartialEq)]
struct Full;
let options = EncoderOptions::default();
let mut encoder = Encoder::new(options)?;
let mut staging = Vec::with_capacity(compress_bound(128 * 1024, options).unwrap());
let mut sent = 0;
let mut send = |bytes: &[u8]| {
    sent += bytes.len();
    if sent > 1_000_000 { Err(Full) } else { Ok(()) }
};
let result = encoder
    .write_to(&[7; 300_000], &mut staging, &mut send)
    .and_then(|()| encoder.finish_to(&mut staging, &mut send));
assert_eq!(result, Ok::<(), SinkError<Full>>(()));
# Ok::<(), thin_rust_zstd::Error>(())
```

`SinkError::Sink` returns the error of the sink unchanged and
`SinkError::Codec` reports the encoder. After either, the encoder refuses
every write, flush and finish until `reset`. The receiver discards what it
has accepted, since the sink cannot take back a delivered block.

`Profile::StableV1` freezes the encoding of a given input, level, window,
frame boundaries, dictionary and checksum setting. `Profile::Optimized`
is deterministic within a release. Neither promises the bytes of another
encoder. Keep the encoder and dictionary version with a stored identity.

## Read

`decompress_into` restores the length of the destination on failure.
`Decoder::feed` consumes a prefix and reports how many bytes it wrote.
On `Output`, supply more output space and the unread input suffix.
On `Input`, supply the next chunk. On `Frame`, process the next frame
or call `finish` at the end of the input. The decoder skips skippable
frames without buffering their payloads. A stream must contain a frame.
Reset after a refusal. Cancel by discarding the provisional output and
resetting the state. With `std`, read a `Reader` to EOF to verify the stream.

An error reports the byte offset of the field or block and a typed cause.
Structured inspection uses a `zstd-` code followed by the lower-case kind,
the byte field `limit` for window and output refusals, then `offset` in bytes.
A checksum detects accidental changes. Authenticate untrusted data separately.

## Dictionaries

Choose `Dictionary::Raw` for at least eight bytes of shared history or
`Dictionary::Formatted` for an RFC dictionary. Call `prepare` and share
the result by reference. Set it on both streams before writing or reading.
A stream with no dictionary ID cannot identify the right raw history.
Use a checksum and bind the dictionary to the data in the surrounding format.

`Trainer::create` wraps a history with initial tables and repeat offsets.
`Trainer::train` selects sample regions under a byte budget. Give public
dictionaries an ID from 32768 through 2147483647. Test compression on
independent records before distributing a dictionary.

## Portability

The library uses `core`, `alloc`, `thin-rust-error` and `thin-rust-xxh64`.
Disable default features for a target without the standard library.
The default `std` feature adds I/O adapters and runtime CPU detection.
No file, clock, thread or environment variable is required.
The [optimization guide](OPTIMIZATIONS.md) covers allocation, CPU dispatch,
[mixed-log decoding](OPTIMIZATIONS.md#mixed-log-decoding) and the
[frequency and match selection experiments](OPTIMIZATIONS.md#encoder-experiments).
