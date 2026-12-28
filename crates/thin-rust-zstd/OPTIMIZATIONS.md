<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-zstd`

## Resources

Set the window and cumulative output limits. The streaming decoder keeps
one window and up to two further blocks of history, partial input and
literals. A block holds at most 128 KiB. Frame inspection allocates nothing.

## Automatic

The encoder tests for runs and chooses a raw block when compression costs
more. The optimized profile recognizes short periods. At levels up to
three it samples the alphabet and adjacent pairs to avoid building an
index on likely incompressible blocks. It can miss a saving. Level zero
uses level three. At this level the optimized profile indexes a sample of
positions inside matches and keeps only the latest position in each slot.
For more than 512 sequences in a block the optimized profile writes
adaptive tables directly. A predefined table can sometimes cost less.

The decoder interleaves four independent Huffman streams and loads up to
five codes per lane together. A sequence reads three ordered fields at
a time when they fit one word. Table construction and tails share the
same checks as the scalar case. A whole stream uses the destination as
history and rolls back its length on failure.

## Opt-in

Use `EncoderOptions::backend` to compare a named match search against
`Backend::Portable`. On x86-64 the native paths check AVX2 or AVX-512BW
before a vector load. The Arm path compares whole arrays on targets with
NEON. Builds without `std` use the features of the target. WebAssembly
uses safe Rust for the complete operation.

## Maximum throughput

Prepare the dictionary once. After setting it on an encoder, call
`Encoder::prepare` and reserve the result of `compress_bound` in the
destination. Reuse the buffers with `compress_into`. For decoding call
`Decoder::prepare` with the largest expected window and provide enough
output space. Each `workspace_bytes` counts reserved vector storage.
It excludes the object itself, the dictionary and the destination.

On the mixed workload below the encoder reserves 861344 bytes and
the decoder reserves 1661 bytes when given the whole input at once.

| Operation | Allocation behavior |
| --- | --- |
| Header and frame inspection, bounds and backend selection | No allocation |
| Dictionary preparation and cloning | Borrowed history and inline tables |
| Dictionary creation | One vector that may grow with the history |
| Training | A dictionary vector, a histogram and a list of regions |
| Stream construction, dictionary selection, reset and workspace inspection | No allocation |
| Preparation | Reserve each work buffer once up to the selected size |
| Prepared write, flush, finish, feed and whole-buffer calls | No growth within the prepared window and destination capacity |
| One-shot functions | Allocate scratch on demand and grow the result as needed |
| Standard I/O | Reader uses decoder storage. Writer also retains a buffer for encoded blocks. I/O errors and the underlying adapters can allocate. |

## Minimum memory

Inspect headers and extents in place. For a short message, let the
buffers grow on demand. A streaming reader can discard verified frames
as they arrive. A whole-buffer reader retains the complete result. Use
`feed` with a fixed slice for a bounded destination. Bound compressed
input separately since skippable frames produce no output.

Training uses 16384 frequency counters and one candidate per region of
up to 64 bytes. It orders regions by frequency, discounting covered
regions before copying, and emits a formatted dictionary. The encoder
indexes at most the last 128 KiB of dictionary content for the first
block. Ordinary match searches stay within a block. Periodic input can
carry its last period into the following block.

## Trade-offs

An independent frame allows a reader to start at a known boundary and
costs a header, fresh history and any checksum. A compressed frame may
have many valid encodings. Compare decoded data across implementations.
Use the stable profile to keep bytes across upgrades.

Run `make bench CRATE=thin-rust-zstd` for native measurements. The benchmark
uses release builds, a single worker, reusable destinations, a warm-up
and 15 batches. Each row reports the median, minimum and maximum
nanoseconds per operation. It verifies decoded bytes outside the clock.

## Measurements

On a Ryzen AI Max+ 395 running Linux 7.3.8 with rustc 1.103.0-nightly
(47a8f579a), encoding 125000 bytes of repeated rows gave the following
times with the worker pinned to logical CPU 6. Each result occupied 76 bytes. The same benchmark varies the
suffix in the mixed case. These comparisons include the checksum.

| Path | Repeated, ns | Mixed, ns |
| --- | ---: | ---: |
| Portable | 18904 (18449 to 20740) | 135069 (104450 to 144403) |
| AVX2 | 13494 (13409 to 15110) | 133604 (133053 to 140404) |
| AVX-512BW | 11495 (11484 to 13700) | 135576 (134070 to 144292) |

Long equal runs benefit from the wide comparisons. The mixed case
produces 3069 bytes with little difference between median times. The Arm build uses safe Rust.
Its timing requires a native Arm host.

The portable example compresses a 168-byte record, compares it with
the frozen encoding, decodes the record and checks an output refusal.
On the same logical CPU, Node.js 27.0.0-alpha.0.5.0 ran the release
`wasm32-unknown-unknown` example in 2363 ns per invocation (1483 to 13284).
Instantiate once without imports, call the exported main with two zeros,
discard two batches of 1000 calls and time 15 more with the host clock.
The example includes allocation. The timing excludes module loading.
