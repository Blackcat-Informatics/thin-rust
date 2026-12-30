<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# JSON events and formatted output

## Resources

Borrow plain strings and numbers. Read each string body as written and
decode it once on the caller's account. Bound input, output, depth and
scratch storage. Stream strings in parts or split JSON Lines into
independent ranges. Reuse the output buffer.

## Automatic

The reader and writer each keep a stack proportional to nesting depth.
They walk containers iteratively. Unescaped keys, string values and
numbers borrow the source. The first 16 reader frames and eight writer
frames fit inline.
Validation and skipped values check escapes without storing decoded text.
Long native strings use one search for the first quote, backslash or
control byte. A short scalar prefix avoids group setup on small keys.
Short strings and WebAssembly use byte classes. Both document readers
keep grammar state between events. A complete plain token in a chunk
needs no copy into a token buffer.
Ordered output writes each event as it arrives.

## Opt-in

Sorting holds decoded keys and member ranges for open objects.
Reordering an object copies its formatted contents through one reusable
string. An object already in order needs no such copy. Redaction still
checks every value. Exact mode validates once before copying the input.

## Maximum throughput

Reuse a `Formatter` and clear the destination between documents. Use
`retained_bytes` to monitor heap capacity and `release` to return it.
Reuse one decode buffer with `Reader::next_event_into`. Prefer `Reader`
for complete input and `JsonLines` for independent records.
Use `read_batch` when the caller needs several events at once. Slots
borrow unescaped spans and reuse owned storage when an escaped string
replaces another escaped string. Alternating escaped and plain text can
drop that capacity. For one event at a time, reuse a single scratch string.
Emit events directly for typed data. Reserve `first_difference` for a
mismatch. Run `make bench CRATE=thin-rust-json` to measure the cost of each
representation on the same small document.

## Minimum memory

Use `validate_str` for text or `validate` for bytes. To inspect a subset,
borrow the wire text with `skip_value`. Use `select_fields` for a short
list of names. It compares each decoded key against the list until all
slots have matches, then checks the remaining input of the object without
storing any more decoded keys. It keeps the first value for each name.

`Limits::work` bounds each escape
buffer and separately the sum of live key records, decoded key bytes and reorder text. Each key
record costs the size of a `String` and a pair of `usize` values. The limit
counts used bytes and excludes spare capacity. Comparison can retain both
formatted documents and a path of decoded keys or array indices.

## Streams

A `StreamReader` holds at most one split token, one decoded escape buffer
and a stack bounded by depth. Set `Limits::input` for the whole document
and the token limit for the largest encoded scalar or delimiter. Plain
strings can exceed `Limits::work`. An escape charges the whole decoded
string to that limit. Spare capacity can exceed used bytes.
A `JsonLines` reader borrows records ending in the current chunk and
buffers only records that cross a chunk boundary. Its input limit applies
per record. The host controls chunk size, scheduling and I/O.

Use a 64-bit target for a single document over 4 GiB. Input positions and
cumulative writer budgets use `usize`. JSON Lines uses a `u64` record
count and record-relative positions. Drain ordered output regularly to
bound the destination by the output between calls. A single event can
expand during quoting. Sorting can require an entire object in memory.

For a terabyte of independent records, prefer JSON Lines. Give each
record its own input budget and use `Formatter::format_line` to append a
compact record with LF. For parallel work, retain any incomplete trailing
line for the next window. Only pass complete records or the final window
at EOF to `visit_records`, `partitions` or `par_visit_records`. Bound the
carry by the record limit. Add the window start to buffer-relative error
offsets. The callback receives an absolute record start within the buffer
and returns errors relative to that record.

Use `partitions` with a host pool or enable `std` on a native target to
use `par_visit_records`. Set a worker bound including the calling thread.
Each range ends at a line boundary. One long record can leave workers idle.
Allow space for each thread stack and each visitor's scratch. Parallel
callbacks can observe later records before an earlier failure. Stage
results by byte offset if ordering or atomic publication matters.

For a large array, exhaust each chunk with `StreamReader::next_event`
or `visit_chunk`. Handle the possible last number from `finish`.
The encoded token limit applies even when a whole token fits in a chunk.
For larger strings use `FragmentReader`. It lends decoded text, carrying
at most 12 bytes across a split scalar or escape pair. Set `max_string`
for each encoded key or string including quotes and `max_token` for
everything else. Only depth and split non-string tokens need heap storage.
The fragment reader and `next_raw_located` leave `Limits::work` unused. A 512 KiB string plus an
escaped tab in 1 KiB chunks uses zero reader heap capacity with that limit
set to zero.

Pass parts to `Writer::fragment` and drain regularly. Use whole keys for
redaction, sorting or duplicate checks. A sink can see earlier output
before a later error. Use a temporary destination for atomic publication.

### Large file check

From the repository root, announce the run and use
`python3 -B tools/json_stream.py .stage` with 5 GiB of scratch space.
The command removes its temporary file. It checks 260,415 versioned
records in one array, including escaped duplicate names, nested arrays,
raw UTF-8, a surrogate pair, punctuation, an exponent and a long payload.
The check reads
4,303,357,881 bytes and drains 4,299,972,486 bytes on a 64-bit host.
With Rust 1.103.0 nightly in release mode on x86-64 Linux, the reader
retained 31,608 bytes and the output string retained 66,060 bytes.
The separate input buffer held 65,521 bytes. These are capacities
for this document shape, excluding stack and allocator overhead.

### Terabyte string check

On the native release host described below, a separate caller feeds
`FragmentReader` a single string of 1,000,000,000,000 encoded bytes.
Set the input and string limits to that length, the other token limit
to one and the work limit to zero. Send an opening quote, then reuse
a buffer of 65,521 ASCII letters. Shorten the last part to 21,076 bytes
and send the closing quote separately. Check the decoded length,
position and retained capacity after each part, then call `finish`.

The reader consumed 15,262,283 text parts and returned 999,999,999,998
decoded bytes. It retained zero heap bytes throughout. The caller owns
the input buffer. This check exercises the size counters and storage
bounds on a cache-resident input. It excludes I/O and output.

## Trade-offs

Ordered output retains differences in key order and duplicates. Sorting
makes order irrelevant at the cost of additional storage and comparisons.
Neither pretty mode preserves the original escape spelling or whitespace.
Choose exact mode for those distinctions.

## Measured costs

These measurements use thin-rust-json 0.1.0 with thin-rust-byte-search
0.1.1 unless specified. The x86-64 Linux 7.3.8 host has a Ryzen AI Max+ 395 and 93 GiB of
RAM. Unless specified, one worker ran on logical CPU 2 with Rust 1.103.0 nightly
(`47a8f579a`), Cargo nightly (`27b02cce6`), the release profile and
`-C target-cpu=native -C strip=none`. Other jobs ran on the host.
Each table gives the median of 25 rotating batches with the lower and
upper quartiles in parentheses.

### Streaming throughput

Each traversal consumes about 2 MiB of prepared data. The complete
reader and the chunk reader consume an array. JSON Lines uses LF after
each record. All three consume every event and check the count, allowing
for the outer array. The complete and line readers share a reusable
decode buffer across calls. The stream reader uses a 20 KiB token limit.
Each chunk holds up to 65,521 bytes. Rates are decimal MB/s excluding
file I/O and output.

| Records | Complete `Reader` | `StreamReader` | `JsonLines` |
| --- | ---: | ---: | ---: |
| Nested records with escaped text | 559 (537–582) | 252 (243–257) | 528 (516–559) |
| Four numbers per array | 533 (510–551) | 211 (208–217) | 334 (329–342) |
| Strings of 16,381 ASCII bytes | 16,245 (15,399–16,336) | 11,254 (11,121–11,325) | 11,542 (10,881–12,019) |

Repeat the workload from the repository root with an existing scratch
directory. This mode runs in memory and takes seconds after compilation.

```sh
RUSTFLAGS='-C target-cpu=native -C strip=none' taskset -c 2 python3 -B tools/json_stream.py .stage --throughput
```

The file check exercises byte accounting past 4 GiB. These rates
exclude storage, decompression, application work and output. They do
not estimate end-to-end throughput for a terabyte.

### Paired parser measurements

The reference is `1a53ffb` with byte-search 0.1.0. One executable
alternates the two parsers within each pair. The workloads use the same
shapes as above with an exponent of +0030 in place of +3000 so that
numeric visitors can represent it. The caller checks event counts,
decoded text lengths and number counts. Validation checks acceptance
alone. Each cell gives the throughput multiple over the reference.
Absolute rates vary with host load and the work done per event.

| Input | Complete | Chunked | JSON Lines | Validation |
| --- | ---: | ---: | ---: | ---: |
| Nested | 1.21 (1.20–1.22) | 2.04 (2.02–2.07) | 1.14 (1.12–1.15) | 1.05 (1.04–1.06) |
| Numbers | 1.23 (1.23–1.27) | 2.32 (2.28–2.35) | 1.18 (1.17–1.20) | 1.06 (1.04–1.09) |
| Long strings | 3.31 (3.30–3.33) | 2.91 (2.89–2.92) | 2.78 (2.74–2.81) | 3.32 (3.28–3.34) |

The native executable uses vector byte equality and unsigned comparisons
in the long string scan. Code generation depends on the target. Inlining
the shared grammar step lets the compiler specialize validation separately
from decoding. With ordinary inlining the nested and numeric validation
ratios in a separate development run were 0.81 and 0.73.

### Choosing a caller

A separate release caller uses the same three shapes, counts decoded
bytes and events, and runs on logical CPUs 2 through 5. The last two rows
validate complete JSON Lines buffers without decoding data for the visitor.
The four-worker call includes thread creation and joining. Rates are MB/s.

| Operation | Nested | Numbers | Long strings |
| --- | ---: | ---: | ---: |
| Reuse one decode buffer | 517 (426–582) | 518 (434–581) | 15,369 (14,118–15,821) |
| Read 32 event slots | 383 (341–447) | 388 (351–441) | 15,881 (14,690–16,230) |
| Pull chunk events | 239 (214–256) | 234 (201–269) | 10,636 (9,989–10,819) |
| Visit chunk events | 232 (223–258) | 235 (217–267) | 10,766 (9,900–11,249) |
| Read string fragments | 199 (174–218) | 171 (143–181) | 14,953 (13,664–15,285) |
| Validate lines serially | 463 (408–522) | 469 (405–504) | 12,321 (11,243–12,612) |
| Validate lines on four workers | 955 (842–1,095) | 864 (774–959) | 11,269 (10,656–13,448) |

Batching trades CPU for the ability to hold several events. Fragment
delivery avoids copying long split strings but adds calls on small
values. At this window size parallel validation helps most with many
small records. Selecting only the first `version` field in each nested
record reached 430 MB/s (375–471) against 414 MB/s (377–547) for an event
loop extracting the same raw value. The spreads overlap.

### Other Rust readers

A separate run on the paired inputs compares streaming event traversal
with a `serde_json` 1.0.157 visitor and `json-event-parser` 0.3.0. Both
use a 65,521-byte buffered reader. Each caller checks the same counts.
The visitor converts numbers and rejects the original +3000 exponent.
The event readers preserve the number text. Rates are MB/s.

| Input | `StreamReader` | `serde_json` | `json-event-parser` |
| --- | ---: | ---: | ---: |
| Nested | 362 (348–367) | 455 (438–465) | 261 (252–265) |
| Numbers | 303 (293–306) | 397 (378–414) | 139 (134–145) |
| Long strings | 11,574 (11,447–11,733) | 648 (626–652) | 1,638 (1,573–1,660) |

On 15,196 nested JSON Lines records, the calling thread made three
allocator calls including one resize with `JsonLines` and a reused decode
buffer. The same chunk framing with a fresh `serde_json` visitor per
record made 15,198 calls including one resize. A separate release build
used `thin-rust-alloc-probe` and excluded input preparation.

### Formatting and allocations

These formatting measurements use `1a53ffb` with byte-search 0.1.0.
The comparison uses ordered `format_into` with a reused destination.
The reference is the single-buffer implementation at `4c3f1cf`.
Each batch warmed up to at least 0.6 ms. Times are microseconds per
document. The numeric input repeats `-100.0e+02` and the escaped input
repeats `"a\u0062c\n"`.

| Input | Reference | With reusable internals |
| --- | ---: | ---: |
| Small object of 51 bytes | 0.280 (0.276–0.285) | 0.302 (0.298–0.308) |
| One 64 KiB ASCII field | 67.09 (66.40–97.29) | 12.60 (12.35–15.60) |
| Array of 1,024 escaped strings | 42.13 (41.85–43.23) | 43.37 (42.81–44.61) |
| Array of 4,096 numbers | 74.52 (73.31–83.45) | 79.28 (78.24–117.71) |
| Object with 256 keys in reverse order | 14.29 (14.13–14.43) | 15.83 (15.69–16.11) |
| Arrays nested 128 levels deep | 21.67 (21.50–22.09) | 6.38 (6.30–6.42) |

Long plain fields benefit from copying a checked span directly. Short
inputs can cost more CPU even when they allocate less. For the reverse
object, sorted formatting took 15.04 µs (14.90–15.46) against 18.09 µs
(17.99–18.43) for the reference. Sorting still changes the contract.

A separate release build used `thin-rust-alloc-probe` on the calling
thread with reserved destination space. The escaped array used one
eight-byte allocation in ordered mode and none in exact mode. Reading
owned events used 1,024 allocations. A fresh sorted formatter for the
reverse object made 16 allocator calls including 13 resizes. Reusing a
warmed `Formatter` and destination made zero allocator calls in 36
combinations of 12 documents and three modes. A larger document can
require more capacity.

On WebAssembly under Node v27.0.0-alpha.0.5.0, the same 64 KiB field
took 52.7 µs (36.1–56.3) against 208.8 µs (180.0–223.9) for the reference.
With `+simd128` the times were 37.2 µs (35.3–54.5) and 154.2 µs
(143.6–211.7). The small object took 0.839 µs (0.538–0.949) against
0.809 µs (0.723–0.865) on the base target. These release builds used
the default Wasm CPU. Ten warm rounds preceded timing. Each batch
includes one output allocation and one reference check, amortized over
32 long calls or 2,048 small calls. Startup is excluded.
