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
Through level three, the optimized profile writes adaptive tables
directly for more than 512 sequences in a block. From level four it
compares the encoded costs of the available modes for each alphabet.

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
| Prepared write, flush and finish to a sink | No growth when `staging` holds `compress_bound` of one block |
| One-shot functions | Allocate scratch on demand and grow the result as needed |
| Standard I/O | Reader uses decoder storage. Writer also retains a buffer for encoded blocks. I/O errors and the underlying adapters can allocate. |

## Minimum memory

Inspect headers and extents in place. For a short message, let the
buffers grow on demand. A streaming reader can discard verified frames
as they arrive. A whole-buffer reader retains the complete result. Use
`feed` with a fixed slice for a bounded destination. Bound compressed
input separately since skippable frames produce no output.

To forward a stream of unknown length, use `write_to` and `finish_to`.
Output staging is separate from `workspace_bytes` and holds one encoded
block at most. That is 131100 bytes for the default options, whatever the
length of the stream. A smaller window or `unit_size` lowers it.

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

The portable example compresses a 168-byte record, compares it with
the frozen encoding, decodes the record and checks an output refusal.
On the same logical CPU, Node.js 27.0.0-alpha.0.5.0 ran the release
`wasm32-unknown-unknown` example in 1822 ns per invocation (1290 to 9100).
Instantiate once without imports, call the exported main with two zeros,
discard two batches of 1000 calls and time 15 more with the host clock.
The example includes allocation. The timing excludes module loading.

## Native Arm measurements

The same level-three benchmark runs on a native GitHub Actions
`ubuntu-24.04-arm` host with rustc 1.103.0-nightly (`69d1f356e`).
The runner reports no processor model in the job log. One worker
uses the default CPU affinity. Times are median nanoseconds per
operation with the range across 15 batches.

| Input | Frame bytes | `Arm64` encode | Portable encode | Decode with `Arm64` frame |
| --- | ---: | ---: | ---: | ---: |
| Short | 63 | 319 (318 to 508) | 315 (314 to 339) | 328 (309 to 335) |
| Repeated | 76 | 11380 (11345 to 15386) | 15086 (14977 to 15710) | 9036 (9005 to 9219) |
| Mixed | 3069 | 127753 (127438 to 131556) | 121703 (121217 to 125090) | 32881 (32841 to 35378) |
| Logs | 50339 | 1374594 (1366293 to 1386522) | 1327512 (1319436 to 1333686) | 337436 (336000 to 349540) |

`Backend::Arm64` shortens median encoding time by about 25 percent on repeated
rows. Portable encoding takes less time on the mixed input and logs.
Measure both paths on the intended workload before choosing a backend.

## Output delivery

A reserved vector holds the whole encoded stream before the host sees it.
A sink receives each block as soon as it is encoded and stages only that
block. The comparison encodes 8 MiB of log records or pseudo-random bytes
with the default options and a prepared encoder. The host copies every
output byte once into a fixed 64 KiB buffer.

- `compress_into` and `write` append to a vector reserved with `compress_bound`.
- The drained vector receives 128 KiB of input per `write` and is emptied
  after each call.
- The sink uses `write_to` and `finish_to`.

All four produce output of the same length, on native Rust and on WebAssembly,
and `tests/sink.rs` compares the bytes of the vector and the sink. No path
allocates after preparation, so the peak equals the retained storage. The
encoder workspace adds 1312896 bytes to each. `compress_into` reads its
input in place and the other paths copy each input byte once into the
encoder. Each path writes every output byte to its vector, then copies it to the host.

| Path | Output storage, bytes | Input copied, bytes | Largest piece, logs | Largest piece, random |
| --- | ---: | ---: | ---: | ---: |
| `compress_into` | 8388825 | 0 | 958646 | 8388810 |
| `write`, reserved vector | 8388825 | 8388608 | 958646 | 8388810 |
| `write`, drained vector | 131100 | 8388608 | 15700 | 131081 |
| `write_to` | 131100 | 8388608 | 15700 | 131081 |

Times are median milliseconds with the range across 31 batches of one call,
rotating the order of the paths. Native Rust and Node.js 27.0.0-alpha.0.5.0
run on logical CPU 6 of the Ryzen host, built with rustc 1.103.0-nightly
(47a8f579a).
Other work was running on the host, so differences within the ranges carry
no conclusion. `make bench CRATE=thin-rust-zstd` repeats the native comparison
of the reserved vector with the sink on the same two inputs.

| Path | Logs, native | Random, native | Logs, WebAssembly | Random, WebAssembly |
| --- | ---: | ---: | ---: | ---: |
| `compress_into` | 39.60 (32.40 to 43.89) | 2.28 (1.57 to 4.81) | 70.54 (39.77 to 194.80) | 3.16 (1.66 to 7.80) |
| `write`, reserved vector | 39.00 (30.55 to 46.31) | 2.84 (1.87 to 5.70) | 71.16 (41.39 to 280.84) | 3.45 (1.73 to 8.43) |
| `write`, drained vector | 39.57 (33.60 to 54.69) | 1.75 (1.50 to 2.30) | 69.28 (42.65 to 141.85) | 2.12 (1.15 to 39.85) |
| `write_to` | 39.49 (35.15 to 50.66) | 1.71 (1.41 to 4.70) | 65.95 (43.24 to 147.48) | 2.19 (1.27 to 5.18) |

The sink costs no measurable time against draining a vector by hand and
stores about one sixty-fourth of the reserved output. It delivers
provisional bytes. Use `compress_into` when the caller needs all of the
output in memory or none of it, since it restores the vector on failure.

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
saves 100 bytes across the five inputs. Level three keeps the cheaper integer
normalization. Higher levels use the integer search below.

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

## Sequence table search

For a fixed parse, every sequence contributes one symbol to each of
three finite state entropy (FSE) tables. The alphabets represent literal
length, offset and match length. A table costs its description in whole
bytes, the width of the transmitted state and the transition bits for
the actual symbol order. The encoder starts at the first row for the
last symbol. It counts transitions with the same rule used to emit them.

Let `J` be the sum of those three costs in bits, `E` the extra bits for
lengths and offsets and `P` the byte length of the sequence count.
A nonempty section occupies `P + 1 + ceil((J + E + 1) / 8)` bytes.
The first addition pays for the modes byte. The last bit terminates
the shared stream. Byte-aligned descriptions commute with rounding.
The ceiling is monotone, so the cheapest candidate for each alphabet
gives a shortest section over their Cartesian product. Rounding each
alphabet separately would change the objective.

This guarantee fixes the input sequences and incoming tables. It
covers the candidates tried in this block. It leaves open better
distributions, different parses and savings from reuse in later blocks.

| Optimized levels | Cumulative search |
| --- | --- |
| 4 through 6 | Compare predefined, valid repeat, constant-symbol and baseline normalized tables. |
| 7 through 12 | Add integer KL proposals for every feasible precision from 5 through 9 for lengths and 5 through 8 for offsets. |
| 13 through 18 | Add a dynamic program that prices the padded description together with estimated payload bits. |
| 19 through 22 | For a winning new distribution try up to twelve transfers of one state between consecutive observed symbols, in both directions where possible. |

For KL proposals a tournament tree selects the largest marginal gain
using base-two logarithms with 40 fractional bits. The result minimizes
the discrete model to that precision. Each observed symbol has positive
mass. A prefix in the dynamic program may differ from the KL prefix
by at most two states. Each of the five deviations keeps eight costs,
one per possible bit residue in the description. Transitions charge
the count field and any intervening zero run. The final step charges
padding. The encoder evaluates the resulting proposals with actual
transitions, keeping the first candidate on ties. Only compressed
blocks that carry sequences replace the history. A formatted dictionary
supplies the initial tables, including the row order of negative counts.

### Choosing a level

Run `make bench CRATE=thin-rust-zstd` to measure one level from each
search band on the same 428621 bytes of logs. The benchmark uses
checksums and the preferred backend for the higher levels. This run
uses the Ryzen host and release compiler above without CPU pinning.
The AVX-512BW path produces the following medians and ranges in
microseconds over 15 batches of four operations.

| Level | Frame bytes | Encode, µs | Decode, µs |
| ---: | ---: | ---: | ---: |
| 3 | 50339 | 2144 (1668 to 2485) | 411 (348 to 599) |
| 4 | 53919 | 3066 (2919 to 4020) | 351 (349 to 356) |
| 7 | 53635 | 6146 (4636 to 8063) | 376 (346 to 550) |
| 13 | 47351 | 7384 (6167 to 8679) | 294 (292 to 327) |
| 19 | 47634 | 10279 (9731 to 12798) | 292 (290 to 338) |

Level three encodes these logs fastest. Level thirteen gives the
smallest frame. The match search changes at the same boundaries as
the table search, so use the fixed-depth comparison below to isolate
the contribution of table choice.

### Controlled comparison

The control is `75d8ce1`. The host and release compiler match the native
measurements above. One worker on logical CPU 1 uses the default window,
no checksum, a prepared encoder and a reused output. The five inputs
above total 1562983 bytes. After warming each variant, rotate the order
over 15 batches per input. Each batch makes one plus the integer quotient
of 300000 and the input size in calls. For each batch index sum the five
per-call times. Times below give the median and range of those sums.
Both the Rust decoder and Zstandard CLI 1.6.0 reproduce all five inputs.

| Level | Control bytes | Search bytes | Control ms | Search ms |
| ---: | ---: | ---: | ---: | ---: |
| 3 | 387400 | 387400 | 16.2 (14.3 to 28.9) | 16.4 (13.7 to 21.8) |
| 4 | 403092 | 403005 | 25.4 (21.6 to 31.2) | 32.3 (28.7 to 65.5) |
| 7 | 401221 | 400346 | 33.3 (31.0 to 40.6) | 45.2 (42.0 to 49.2) |
| 13 | 387489 | 386615 | 44.3 (39.7 to 65.4) | 55.2 (51.2 to 164.8) |
| 19 | 387393 | 386525 | 53.6 (49.7 to 87.5) | 77.4 (70.2 to 114.6) |

At level 19 the search saves 868 bytes, about 0.22 percent, for a
44 percent increase in median encoding time. From level four the
prepared encoder reserves 1840898 bytes in vectors, up from 1837184.
The extra 3714 bytes hold the three previous tables. These totals
exclude stack storage. The prepared allocation test covers repeated
and fragmented calls with a dictionary and independent frames.

To separate table choice from match selection, the next comparison
holds search depth at 64. Each column adds one step to the previous
column. Values are complete frame sizes in bytes.

| Input | Control | Modes | KL | Header model | Transfers |
| --- | ---: | ---: | ---: | ---: | ---: |
| Logs | 47507 | 47497 | 47467 | 47467 | 47464 |
| Narrow alphabet | 175134 | 175090 | 174578 | 174578 | 174575 |
| Excerpt | 231 | 231 | 229 | 227 | 227 |
| JSON lines | 81440 | 81403 | 81281 | 81281 | 81276 |
| Sensor CSV | 83081 | 83073 | 82988 | 82987 | 82983 |
| Total | 387393 | 387294 | 386543 | 386540 | 386525 |

Multiple precisions with KL save another 751 bytes after mode selection.
The header model adds three bytes of savings and transfers add fifteen.
The small, synthetic sample and overlapping timing ranges limit how
far these results generalize. Higher levels can produce larger frames
because they also change the parse. The narrow alphabet alone costs
17121 more bytes at level 19 than at level three.

### Order and rounding

A separate exhaustive experiment fixes literal length codes 0 and 6,
offset code 0 and match length code 1 with sufficient incoming history.
Try all 31 positive binary splits of 32 states for each nonconstant
trace of 16 literal length codes. Both other tables use constant mode.
The cost formula matches all 2031554 serialized section lengths.
KL and the padded model choose the same counts here. They miss the
minimum bit count on 15719 of 65534 traces. Each miss costs one bit,
which increases the section by a byte on only 825 traces.

For example, write 1 for code 6 and 0 for code 0 in decode order.
The trace `1111111111111000` minimizes the literal length cost at
three through six states for code 0. The trace `1111111111010101`
has the same histogram and a unique minimum at seven states.
The KL choice of six states costs 40 bits on the second trace.
Seven states cost 39 bits, leaving room for the end bit in five bytes.

### Parallel counters

Independent candidates share a symbol load. The encoder advances
four counters together, then pairs and single counters for the tail.
Running the same search one counter at a time gives identical bytes
and median times of 51.1, 61.1 and 89.3 ms at levels 7, 13 and 19.
The corresponding interleaved medians are 45.2, 55.2 and 77.4 ms.

A separate release experiment compares scalar, portable and x86
gather loops on a deterministic trace over 16 symbols. The timer
includes widening and rearranging the tables for gathers. Incomplete
vectors use scalar tails. Each run checks bit counts and terminal
states against the scalar loop. The table gives median nanoseconds
over 15 batches on the same CPU for 8192 symbols.

| Candidates | Scalar | Two lanes | Four lanes | AVX2 | AVX-512F |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 5 | 163714 | 100097 | 80101 | 164950 | 164122 |
| 12 | 376472 | 191264 | 129829 | 206032 | 378723 |
| 16 | 451244 | 225860 | 156157 | 141633 | 95077 |

Sixteen candidates fill an AVX-512 vector. The encoder has at most
eleven normalized proposals and a separate group of at most twelve
transfers. It uses the portable loop. The isolated counter experiment covers x86 only.

### Related objectives

[Encoding of probability distributions for Asymmetric Numeral Systems](https://arxiv.org/abs/2106.06438)
combines model description cost and expected KL loss in equation 3.
[Efficiency of ANS Entropy Encoders](https://arxiv.org/abs/2201.02514v4)
discusses state overhead and combined costs on pages 22 and 23.
[Asymmetric numeral systems](https://arxiv.org/abs/0902.0271)
discusses initial state choice in section 7.3 and
[the later analysis](https://arxiv.org/abs/1311.2540) treats it in
section 3.7. [The Compression Optimality of Asymmetric Numeral Systems](https://doi.org/10.3390/e25040672)
studies expected rates for different arrangements of symbols.
[Optimal tables for asymmetric numeral systems](https://doi.org/10.1109/ITW62417.2025.11240525)
studies discrepancy. For each signed distribution, Zstandard fixes
the arrangement. The encoder here compares the actual transition
bits for a known symbol order and the shared rounding specified by
[RFC 8878](https://www.rfc-editor.org/rfc/rfc8878#section-4.1.1).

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
