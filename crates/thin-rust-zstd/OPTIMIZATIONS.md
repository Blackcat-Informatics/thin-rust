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
It weighs the estimated cost of short matches against the cost of keeping
the literals. The estimate includes a fixed charge for executing a sequence
and a smaller offset cost for a repeat.
For more than 512 sequences in a block the optimized profile writes
adaptive tables directly. A predefined table can sometimes cost less.

The decoder interleaves four independent Huffman streams and loads up to
five codes per lane together. Each sequence table entry includes the
base value and extra bit count. When the six fields of a sequence fit
in 57 bits the decoder reads them from one word. For wider sequences
it reads the two groups separately. The final sequence has no state transitions.

For short non-overlapping matches the decoder can copy eight literal bytes
and 64 history bytes at a time, retaining only the required prefixes.
This requires room inside both the block and output limits, enough
initialized source bytes and spare destination capacity. Other matches
use exact lengths. A whole stream uses the destination as history and
rolls back its length on failure.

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

The log benchmark mixes 6000 numbered records, 31 namespaces and
varying decimal values. It exercises multiple blocks and short matches.
Run `make bench CRATE=thin-rust-zstd` for native measurements. The benchmark
uses release builds, a single worker, reusable destinations, a warm-up
and 15 batches. Each row reports the median, minimum and maximum
nanoseconds per operation. It verifies decoded bytes outside the clock.

## Measurements

On a Ryzen AI Max+ 395 running Linux 7.3.8 with rustc 1.103.0-nightly
(47a8f579a), encoding 125000 bytes of repeated rows gave the following
times with the worker pinned to logical CPU 6. Each result occupied
76 bytes. The same benchmark varies the
suffix in the mixed case. These comparisons include the checksum.

| Path | Repeated, ns | Mixed, ns |
| --- | ---: | ---: |
| Portable | 20361 (20062 to 21336) | 158588 (110976 to 172571) |
| AVX2 | 13406 (13360 to 13754) | 156110 (113474 to 161337) |
| AVX-512BW | 11480 (11410 to 11886) | 135500 (115768 to 163628) |

Long equal runs benefit from the wide comparisons. The mixed case
produces 3069 bytes. The log case encodes 428621 bytes to 50339 bytes.
With AVX-512BW selected, encoding takes 1970351 ns (1433334 to 2042656)
and decoding takes 517392 ns (495677 to 534264). Only encoding selects
a match search backend. The Arm build uses safe Rust.
Its timing requires a native Arm host.

The portable example compresses a 168-byte record, compares it with
the frozen encoding, decodes the record and checks an output refusal.
On the same logical CPU, Node.js 27.0.0-alpha.0.5.0 ran the release
`wasm32-unknown-unknown` example in 1822 ns per invocation (1290 to 9100).
Instantiate once without imports, call the exported main with two zeros,
discard two batches of 1000 calls and time 15 more with the host clock.
The example includes allocation. The timing excludes module loading.

## Mixed-log decoding

The whole-buffer comparison uses the same host and compiler as the
native benchmark, pinned to logical CPU 1. The input is 428582 bytes
of mixed logs. Each line contains a row number, an example URL with
one of 31 namespaces and a decimal value drawn from a 20-bit range.
The three encoders use level three. The decoder receives the same
compressed bytes in each column of a row.

To generate the input, seed Python's `random.Random` with 5. For each
`i` from 0 through 5999, draw `v` with `randrange(1 << 20)`. Use the
following UTF-8 line with decimal substitutions and a final line feed.

```text
row {i} records from <https://example.org/namespace/{i % 31}> value "{v}"
```

The control is thin-rust at `b6b3e82`. The comparison uses the public
interface of [PurRDF at `8c3c8865`](https://github.com/Blackcat-Informatics/purrdf/commit/8c3c8865c053e1ac68308a6edd7d6b78764441be)
and the Zstandard CLI 1.6.0. Each call constructs a fresh decoder and
output vector. PurRDF receives the exact output size. Thin-rust grows
its vector under that limit. After a warm-up and a byte comparison,
the harness rotates the calling order over 31 batches of five calls.
The table gives median microseconds per call with the observed range.
The host also runs other workloads.

| Frame source | Frame bytes | Control, µs | Current, µs | PurRDF, µs |
| --- | ---: | ---: | ---: | ---: |
| PurRDF | 50055 | 730 (463 to 777) | 520 (331 to 1412) | 475 (323 to 494) |
| CLI | 54203 | 733 (477 to 764) | 528 (344 to 556) | 554 (387 to 567) |
| Thin-rust | 50238 | 707 (485 to 775) | 489 (350 to 550) | 522 (392 to 548) |

The current decoder takes 28 to 31 percent less time than the control
on these logs. It still takes about 9 percent longer than PurRDF on the
PurRDF frame. On a separate 858-byte excerpt from the same logs the
median rises from 7089 ns to 7424 ns. Expanding the three sequence
tables costs 6144 extra inline bytes per decoder or prepared dictionary.
The extra storage is outside `workspace_bytes`. The tables replace
dependent lookups in the sequence loop.

A separate trial reads all six fields through a helper returning an
array. On the PurRDF log frame the median was 532 µs versus 371 µs
for extracting the fields in the sequence loop in the same run.
The decoder keeps extraction in the loop. A second copy path for
matches of at most 16 bytes also lost time on these logs.

## Encoder experiments

Two experiments vary the level-three optimized encoder from the same
control. The release harness uses the same host, a single worker,
prepared streams, reused vectors and no checksums. It rotates six
variants through 15 timed batches after a warm-up. Each batch runs
one plus the integer quotient of 300000 and the input size in bytes.
Decoding uses the control decoder to isolate the effect of frame
contents. Each result must decode to the original bytes, both in Rust
and with the CLI.

### Frequency normalization

[Linear KL-Optimal Frequency Normalisation](https://arxiv.org/abs/2605.00579v2)
gives the objective for allocating a fixed number of entropy states.
The experiment gives every observed symbol one state. Each further
state goes to the largest gain `f × ln(1 + 1/q)`, where `f` counts
occurrences and `q` counts assigned states. Each gain decreases as
the symbol receives more states. Choosing the largest remaining gain
minimizes the Kullback–Leibler divergence in exact arithmetic.

The experiment scans the gains using floating point comparisons for
the three FSE sequence tables. The objective omits the size of the
table descriptions, the final states and padding. The experiment
saves 100 bytes across the five inputs. The encoder keeps integer
normalization to preserve deterministic behavior and avoid the search.

### Match selection

[Bicriteria Data Compression](https://doi.org/10.1137/17M1121457)
studies the trade-off between compressed size and decompression time.
The local experiment compares the estimated saving from a match with
a fixed charge for executing a sequence. It values literals at four
bits each. A short match costs six bits for the codes, the offset
width and a charge of four or eight bits. A usable repeat costs at
most one extra bit. The charge models work and adds no bits to the
stream.

The table gives complete frame sizes in bytes. The first two inputs
use the mixed logs and a 320000-byte sample over 15 byte values.
The excerpt contains the last twelve log records. JSON lines mix
keys, status, a tag and a decimal value. Sensor CSV mixes row and
sensor identifiers, a reading and a status.

| Input | Control | KL alone | Charge 4 | Charge 4 and KL | Charge 8 | Charge 8 and KL |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Logs | 50521 | 50508 | 50290 | 50262 | 50234 | 50208 |
| Narrow alphabet | 161388 | 161377 | 157931 | 157919 | 157454 | 157453 |
| Excerpt | 225 | 225 | 225 | 225 | 225 | 225 |
| JSON lines | 94435 | 94400 | 94225 | 94178 | 94151 | 94101 |
| Sensor CSV | 89974 | 89933 | 86697 | 86642 | 85336 | 85286 |
| Total | 396543 | 396443 | 389368 | 389226 | 387400 | 387273 |

The eight-bit charge on matches of four through eight bytes saves
9143 bytes overall. The combined variant saves only another 127 bytes.
The optimized encoder uses the eight-bit charge at level three. StableV1 retains its
original match selection.

A separate run also examines the next position before choosing a
match. With the eight-bit charge the total falls to 382488 bytes.
Adding KL reduces it to 382387 bytes. Lookahead costs extra search
time on mixed logs, so level three omits it.

### Timing on mixed logs

The medians and ranges below are microseconds per operation. Each
lookahead comparison has its own control because machine load varies
between runs. Small timing differences fall within the observed spread.

| Variant | Encode, µs | Decode, µs |
| --- | ---: | ---: |
| Control | 1656 (1439 to 2073) | 577 (455 to 707) |
| KL alone | 1728 (1489 to 2656) | 582 (455 to 762) |
| Charge 4 | 1664 (1446 to 2138) | 572 (454 to 769) |
| Charge 4 and KL | 1724 (1511 to 2113) | 575 (455 to 695) |
| Charge 8 | 1660 (1448 to 2895) | 576 (454 to 1821) |
| Charge 8 and KL | 1780 (1513 to 2124) | 605 (455 to 800) |
| Lookahead control | 1901 (1865 to 2481) | 610 (599 to 712) |
| Lookahead with charge 8 | 2196 (2084 to 3838) | 626 (609 to 747) |
| Lookahead with charge 8 and KL | 2300 (2218 to 2522) | 623 (612 to 778) |

## Further reading

The wire rules for [sequences](https://www.rfc-editor.org/rfc/rfc8878#section-3.1.1.3.2)
and [entropy coding](https://www.rfc-editor.org/rfc/rfc8878#section-4)
govern the order of reads and the end of each stream. Three related
lines of research inform the experiments and the choice of workloads.

- [Engineering a Faster Huffman Decoder](https://doi.org/10.1109/DCC66757.2026.00029)
  studies canonical Huffman decoding. The literal decoder here processes
  independent streams together.
- [Interleaved entropy coders](https://arxiv.org/abs/1402.3392v1)
  describes how independent states expose parallel work. The three
  sequence states here share a single reverse bitstream.
- [Effective Construction of Relative Lempel-Ziv Dictionaries](https://doi.org/10.1145/2872427.2883042)
  discusses substring coverage. Training here discounts four-byte
  strings already represented in selected regions.
