<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-deflate

DEFLATE ([RFC 1951](https://www.rfc-editor.org/rfc/rfc1951)) and gzip
([RFC 1952](https://www.rfc-editor.org/rfc/rfc1952)), for a whole slice or a
stream in parts. The decoder checks every gzip member, holds a limit on its
output and says what it refuses and where. The encoder gives the same bytes
on every machine.

The dependencies are `thin-rust-crc32` and `thin-rust-error`. The crate
builds for `wasm32-unknown-unknown`, and without its default feature for
targets that have `core` and `alloc` only. It contains no unsafe code.

```toml
[dependencies]
thin-rust-deflate = "0.1.1"
```

## Example

```rust
use std::io::{Read as _, Write as _};
use thin_rust_deflate::{ErrorKind, GzipDecoder, GzipReader, GzipWriter, Level, gzip};

// A message at hand, with a limit on what it may become.
let packed = gzip::compress(b"the same words, the same words", Level::DEFAULT);
let message = gzip::decompress_with_limit(&packed, 1000)?;
assert_eq!(message, b"the same words, the same words");

// A refusal is a value with the offset of the fault.
let refused = gzip::decompress(b"text").unwrap_err();
assert_eq!((refused.kind(), refused.offset()), (ErrorKind::NotGzip, 0));

// In parts of any size, without a reader or a thread.
let mut decoder = GzipDecoder::new();
let mut out = Vec::new();
for part in packed.chunks(7) {
    decoder.feed_to_vec(part, &mut out)?;
}
decoder.finish()?;
assert_eq!(out, message);

// Over `std::io`, with the `std` feature.
let mut writer = GzipWriter::new(Vec::new(), Level::BEST);
writer.write_all(b"line\n")?;
let file = writer.finish()?;
let mut text = String::new();
GzipReader::new(file.as_slice()).read_to_string(&mut text)?;
assert_eq!(text, "line\n");
# Ok::<(), std::io::Error>(())
```

## What it reads and writes

| Job | gzip | Raw DEFLATE |
| --- | --- | --- |
| Compress a slice | `gzip::compress` | `deflate::compress` |
| Compress in parts | `GzipWriter` | `Deflater` |
| Reuse an encoder | `gzip::append_member` | `Deflater::restart` |
| Bound the output and reserve room | `gzip::compress_bound`, `gzip::try_reserve` | `deflate::compress_bound`, `deflate::try_reserve` |
| Decompress a slice | `gzip::decompress`, `gzip::decompress_with_limit` | `inflate::decompress`, `inflate::decompress_with_limit`, `inflate::decompress_into` |
| Decompress in parts | `GzipDecoder`, `GzipReader` | `Inflater` |

The crate does not provide the zlib container of
[RFC 1950](https://www.rfc-editor.org/rfc/rfc1950), which has another header
and an Adler-32 checksum. It has no preset dictionary and does not return the
name, time or comment of a gzip header.

`common_prefix_len` gives the length of the common prefix of two slices. The
encoder measures a match with it, and it serves alone for sorted keys.

## Decoding

- Every member of a gzip file is decoded. The checksum and the length of each
  one are checked, and bytes after the last member are refused.
- Set a limit for input that you do not trust. DEFLATE can expand to about a
  thousand times its size. The limit counts the output of one file, with all
  its members. The result gets no room for more bytes than the limit admits.
- Bound the length of the input as well. Blocks without output never reach the
  limit, and each one can carry new code tables. The header of a block makes
  the decoder write fewer than 7,000 table entries of four bytes, whatever it
  holds, and the tables of the fixed code are built once. In 1 MiB of empty
  dynamic blocks, alone or in turn with fixed ones, the work is at most 256
  entries for each byte of input. A test counts it. So the time stays in
  proportion to the length of the input.
- One `GzipDecoder` reads one file. Call `reset` before the next one, after
  success as after a refusal. It keeps the buffers and the limit.
- Decoded bytes arrive before the checksum that covers them. Trust them only
  when the decoder has finished without an error.

`Error::kind` names what is wrong and `Error::offset` says where in the
input. Both are the same however the input is divided. The error implements
`StructuredError`. Its codes begin with `deflate-` or `gzip-`, and its last
field is `offset`. With the `std` feature it converts to `std::io::Error`.

| Refused | Kinds |
| --- | --- |
| A block | `InvalidBlockType`, `StoredLengthMismatch` |
| A dynamic header | `TooManyLengthCodes`, `RepeatWithoutPrevious`, `CodeLengthsOverrun`, `OversubscribedCode`, `MissingEndOfBlock` |
| Data | `InvalidCode`, `InvalidLengthSymbol`, `InvalidDistanceSymbol`, `DistanceTooFar` |
| A gzip header | `NotGzip`, `UnsupportedMethod`, `ReservedFlags`, `HeaderCrcMismatch` |
| A gzip trailer | `CrcMismatch`, `SizeMismatch` |
| The end | `Truncated`, `Empty`, `TrailingData`, `TrailingGarbage` |
| The limit of the caller | `LimitExceeded` |

An incomplete code is accepted when the data never uses a missing pattern. A
later version can add kinds, so a `match` needs a wildcard arm.

## Encoding

The output depends on the input, the level and the places of explicit
flushes. It does not depend on the processor or on the division of the input.
A gzip header carries no time, no name and no operating system. A later minor
version can choose other matches, so compare decoded bytes across versions.
The bytes are not those of another encoder.

`Level` runs from 0, which stores the input, to 9. The default is 6.

To write several members to one file, reuse the encoder and append to the
same vector. This example reserves the working storage and the output before
each is used.

```rust
use thin_rust_deflate::{Deflater, Level, gzip};

let mut encoder = Deflater::try_new(Level::DEFAULT)?;
let mut file = Vec::new();
for record in [b"one ".as_slice(), b"two"] {
    gzip::try_reserve(&mut file, record.len())?;
    gzip::append_member(&mut encoder, record, &mut file)?;
}
assert_eq!(gzip::decompress(&file)?, b"one two");
# Ok::<(), Box<dyn std::error::Error>>(())
```

For raw streams, call `finish` before `restart`. A restart keeps the level
and buffers and clears the match history and byte count. A gzip append takes
a new, restarted or finished encoder and leaves it finished. Both operations
return `UnfinishedStream` if a raw stream is in progress, even after an
empty `sync_flush`. A refusal preserves the stream and output.

The output bounds cover one complete stream or member without explicit
flushes. They return `None` if the bound exceeds `usize`. Each `try_reserve`
reserves additional room after existing bytes. It reports a capacity or
allocation failure as `TryReserveError`.

## The `std` feature

| Form | Dependency line | Holds |
| --- | --- | --- |
| Default | `thin-rust-deflate = "0.1.1"` | Everything |
| `core` and `alloc` | `thin-rust-deflate = { version = "0.1.1", default-features = false }` | Everything but the items below |

The feature adds `GzipReader`, `GzipWriter` and the conversion to
`std::io::Error`. With it, the checksum asks the processor which instructions
it has. It changes no result. The crate reads no environment variable.

## Cost

- A decoder holds a window of 128 KiB and its code tables, at most
  `Inflater::max_live_heap_bytes` together. It keeps them for later members,
  so a warm decoder that writes to a buffer with room allocates nothing.
- `Deflater::max_live_heap_bytes(level)` bounds the encoder's buffers.
  `new` grows token storage as needed and `try_new` reserves the full amount.
- At level zero, compressing a whole slice allocates only its result.
- A returned `Vec` grows as needed.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.
