<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-deflate

DEFLATE ([RFC 1951](https://www.rfc-editor.org/rfc/rfc1951)) and gzip
([RFC 1952](https://www.rfc-editor.org/rfc/rfc1952)), for a whole slice or a
stream in parts. The zlib functions take whole slices. The decoder checks every gzip member, holds a limit on its
output and says what it refuses and where. The encoder gives the same bytes
on every machine.

The dependencies are `thin-rust-crc32` and `thin-rust-error`. The crate
builds for `wasm32-unknown-unknown`, and without its default feature for
targets that have `core` and `alloc` only. The only unsafe operation
selects the BMI2 decoder loop after checking processor support on x86-64.

```toml
[dependencies]
thin-rust-deflate = "0.1.5"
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
| Decompress a slice | `gzip::decompress`, `gzip::decompress_with_limit`, `gzip::decompress_into` | `inflate::decompress`, `inflate::decompress_with_limit`, `inflate::decompress_into` |
| Decompress in parts | `GzipDecoder`, `GzipReader` | `Inflater` |
| Borrow the decoder window | `GzipDecoder::try_feed_member_with` | `Inflater::try_feed_with` |
| Decide about each member | `GzipDecoder::feed_member` | |

For PNG image data, pass all filtered rows to `zlib::compress` once.
Join the IDAT payloads before calling `zlib::decompress_with_limit`.
It checks the [RFC 1950](https://www.rfc-editor.org/rfc/rfc1950) header,
window size and Adler-32 checksum and refuses preset dictionaries and
bytes after the trailer.

```rust
use thin_rust_deflate::{Level, zlib};

let row = [0, 255, 0, 0];
let idat = zlib::compress(&row, Level::DEFAULT);
assert_eq!(zlib::decompress_with_limit(&idat, 4), Ok(row.to_vec()));
```

The gzip decoder reports whether a
gzip header has an extra field, a name, a comment or a time, and does not
return their contents.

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
  success as after a refusal. It keeps the buffers and the limits.
- Decoded bytes arrive before the checksum that covers them. Trust them only
  when the decoder has finished without an error.

### Fallible output

Use `try_feed_member_with` or `try_feed_with` to parse, hash or write
decoded bytes directly from the window. Return `Ok(())` for the whole
piece or `Err(error)` before taking any of it. Each successful call
reports the same progress as its slice counterpart. A member call
stops at each header and checked trailer. Limit compressed bytes
separately by bounding the input passed to the decoder.

On `FeedError::Sink { error, consumed, accepted }`, advance the input
by `consumed` bytes and retain the `accepted` output bytes from this call.
The next call offers the refused piece again, even with empty input.
If processing the piece had side effects, undo them before resuming.
`FeedError::Decode` holds the decoder's persistent refusal. A failed
checksum can follow output already accepted by the sink.

For a reusable vector, `gzip::decompress_into(data, out, limit)` appends
the bytes of all members. The limit covers new bytes alone. Save the
original length to truncate the provisional output on failure.

### Refusals

`Error::kind` names what is wrong and `Error::offset` says where in the
input. Both are the same however the input is divided. The error implements
`StructuredError`. Its codes begin with `deflate-`, `zlib-` or `gzip-`, and its last
field is `offset`. With the `std` feature it converts to `std::io::Error`.

| Refused | Kinds |
| --- | --- |
| A block | `InvalidBlockType`, `StoredLengthMismatch` |
| A dynamic header | `TooManyLengthCodes`, `RepeatWithoutPrevious`, `CodeLengthsOverrun`, `OversubscribedCode`, `MissingEndOfBlock` |
| Data | `InvalidCode`, `InvalidLengthSymbol`, `InvalidDistanceSymbol`, `DistanceTooFar` |
| A zlib stream | `InvalidZlibHeader`, `PresetDictionary`, `AdlerMismatch` |
| A gzip header | `NotGzip`, `UnsupportedMethod`, `ReservedFlags`, `HeaderCrcMismatch` |
| A gzip trailer | `CrcMismatch`, `SizeMismatch` |
| The end | `Truncated`, `Empty`, `TrailingData`, `TrailingGarbage` |
| A limit of the caller | `LimitExceeded`, `ExtraLimitExceeded`, `NameLimitExceeded`, `CommentLimitExceeded` |

An incomplete code is accepted when the data never uses a missing pattern. A
later version can add kinds, so a `match` needs a wildcard arm.

### One member at a time

`GzipDecoder::feed` goes on from one member into the next.
`GzipDecoder::feed_member` decodes the same bytes and also stops twice for each
member, so that the caller can decide what to do with it. `feed_member_to_vec`
does this for a vector.

| Status | When | What the next call does |
| --- | --- | --- |
| `MemberStatus::Header` | The header has ended and passed its checks. Nothing of the content is decoded. | Decodes the content |
| `MemberStatus::End` | The trailer has passed its checks. All output of the member is given. | Reads the header of another member |

`MemberProgress::consumed` says how much of the input the call took. At a stop
it ends with the header or the trailer, and no later byte was taken. The stops
are the same however the input is divided. Calls to `feed` and `feed_member`
can take turns on one decoder.

`MemberHeader` says whether the header has an extra field, a name, a comment
and a modification time other than zero. The decoder skips the fields and
stores none of them. A new decoder accepts them at any length.
`set_extra_limit`, `set_name_limit` and `set_comment_limit` each bound one
field in bytes, without the length before an extra field or the zero byte after
a text. A length at the limit is accepted. A longer field is refused as soon as
the limit is passed.

This caller accepts exactly one member, and none with a name or a comment.

```rust
use thin_rust_deflate::{GzipDecoder, Level, MemberStatus, gzip};

fn only_member(file: &[u8]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut decoder = GzipDecoder::new();
    decoder.set_limit(1 << 20);
    decoder.set_extra_limit(64);
    let (mut out, mut taken) = (Vec::new(), 0);
    loop {
        let progress = decoder.feed_member_to_vec(&file[taken..], &mut out)?;
        taken += progress.consumed;
        match progress.status {
            MemberStatus::Header(header) if header.has_name() || header.has_comment() => {
                return Err("a name or a comment".into());
            }
            MemberStatus::Header(_) | MemberStatus::OutputFull => {}
            MemberStatus::End if taken < file.len() => return Err("more than one member".into()),
            MemberStatus::End | MemberStatus::NeedsInput => break,
        }
    }
    decoder.finish()?;
    Ok(out)
}

let one = gzip::compress(b"one", Level::DEFAULT);
assert_eq!(only_member(&one)?, b"one");
assert!(only_member(&[one.as_slice(), &one].concat()).is_err());
# Ok::<(), Box<dyn std::error::Error>>(())
```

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

## Choosing a parser and reusing buffers

For raw data that will be read often, `deflate::compress_dense` tries a
second parse and keeps the smaller complete stream. It costs more time and
memory than level 9. It can use three-byte matches and choose a shorter
match when that makes the remaining bytes cheaper. Its estimate uses
fixed Huffman prices. Dynamic code costs depend on the entire block.

For separate zlib records, keep a `Deflater` and call `zlib::append_stream`
with a destination that has `zlib::compress_bound` bytes of spare capacity.
Reuse a `ZlibDecoder::default()` with `decompress_into`. On refusal the
destination retains its original contents.

## Chunk encoding and indexed reads

`gzip::ChunkEncoder` produces one member. Each chunk uses up to 32 KiB of
preceding input as history. Keep the chunk size fixed for repeatable bytes.
The ordinary gzip bound excludes explicit flushes and does not apply here.

`gzip::GzipIndex` accepts existing gzip files, including concatenated
members. Construction checks the entire file once under an output limit.
It borrows the input and saves decoder state at intervals of at least
128 KiB. Reads use uncompressed offsets. Increase the spacing to reduce
memory at the cost of decoding farther for each seek.

```rust
use core::num::NonZeroUsize;
use thin_rust_deflate::{Level, gzip};

let spacing = NonZeroUsize::new(256 * 1024).unwrap();
let mut encoder = gzip::ChunkEncoder::new(Level::FASTEST, spacing);
let mut file = Vec::new();
encoder.compress_into(b"alpha beta gamma", &mut file);
let index = gzip::GzipIndex::new(&file, 1024, spacing)?;
let mut word = [0; 4];
assert_eq!(index.read_at(6, &mut word)?, 4);
assert_eq!(&word, b"beta");
# Ok::<(), thin_rust_deflate::Error>(())
```

On native targets with `std`, use `compress_parallel_into` or
`read_parallel_at` with a final `NonZeroUsize` thread budget that includes
the caller. The encoder keeps compressed output and an encoder per worker.
Indexed reads split at checkpoints. A short read may need just one worker.

## The `std` feature

| Form | Dependency line | Holds |
| --- | --- | --- |
| Default | `thin-rust-deflate = "0.1.5"` | Everything |
| `core` and `alloc` | `thin-rust-deflate = { version = "0.1.5", default-features = false }` | Everything but the items below |

The feature adds `GzipReader`, `GzipWriter` and the conversion to
`std::io::Error`. It also enables the native parallel methods and runtime
processor checks for checksums and inflation. It changes no result. The crate reads no environment variable.

## Cost

- A decoder holds a window of 128 KiB and its code tables, at most
  `Inflater::max_live_heap_bytes` together. It keeps them for later members,
  so a warm decoder that writes to a buffer with room allocates nothing.
- `Deflater::max_live_heap_bytes(level)` bounds the encoder's buffers.
  `new` grows token storage as needed and `try_new` reserves the full amount.
- At level zero, compressing a whole slice allocates only its result.
- A returned `Vec` grows as needed.

[OPTIMIZATIONS](OPTIMIZATIONS.md) records the experiments on literal
runs, Adler-32, CPU features, alignment, PNG filters and worker counts.
Its [research notes](OPTIMIZATIONS.md#research-and-design-limits)
link the three papers to the parser, index and encoder. The measurements
include output sizes and cases where parallel reads cost more.
