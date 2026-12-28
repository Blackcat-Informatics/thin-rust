<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# JSON events and formatted output

## Resources

Borrow plain strings and numbers. Bound input, output, depth and scratch
storage. Stream one document with a token limit or JSON Lines with a
record limit. Reuse the output buffer.

## Automatic

The reader and writer each keep a stack proportional to nesting depth.
They walk containers iteratively. Unescaped keys, string values and
numbers borrow the source. The first 16 reader frames and eight writer
frames fit inline.
Validation and skipped values check escapes without storing decoded text.
Long native strings use grouped delimiter searches with bounded lookahead
for control bytes. Short strings and WebAssembly use byte classes.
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
for complete input and `JsonLines` for independent records. Both avoid
locating every token boundary separately before parsing.
Emit events directly for typed data. Reserve `first_difference` for a
mismatch. Run `make bench CRATE=thin-rust-json` to measure the cost of each
representation on the same small document.

## Minimum memory

Use `validate_str` for text or `validate` for bytes. To inspect a subset,
borrow the wire text with `skip_value`. `Limits::work` bounds each escape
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
compact record with LF. For a single large array, pass chunks to
`StreamReader::next_event` until each is exhausted. At EOF handle the
possible last number from `finish`. A length limit applies to each
encoded token even when it fits in a chunk. A single very large string
still needs to fit in memory. Choose ordered output for bounded streaming.
A sink can see earlier chunks before a later error. Keep a separate
temporary destination when the whole result must be atomic.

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

## Trade-offs

Ordered output retains differences in key order and duplicates. Sorting
makes order irrelevant at the cost of additional storage and comparisons.
Neither pretty mode preserves the original escape spelling or whitespace.
Choose exact mode for those distinctions.

## Measured costs

These measurements use thin-rust-json 0.1.0 with thin-rust-byte-search
0.1.0. The x86-64 Linux 7.3.8 host has a Ryzen AI Max+ 395 and 93 GiB of
RAM. One worker ran on logical CPU 2 with Rust 1.103.0 nightly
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
| Nested records with escaped text | 300 (296–302) | 118 (117–120) | 280 (277–281) |
| Four numbers per array | 239 (229–241) | 84 (80–85) | 172 (160–174) |
| Strings of 16,381 ASCII bytes | 3,578 (3,548–3,595) | 2,858 (2,846–2,867) | 3,170 (3,136–3,205) |

Repeat the workload from the repository root with an existing scratch
directory. This mode runs in memory and takes seconds after compilation.

```sh
RUSTFLAGS='-C target-cpu=native -C strip=none' taskset -c 2 python3 -B tools/json_stream.py .stage --throughput
```

Token framing costs the most when each event represents only a few
bytes. A separate run of this command under load gave 232, 96 and
229 MB/s for nested records in the same column order. Use the rates
to compare paths within a run. The large file check exercises byte
accounting past 4 GiB. Neither workload measures a terabyte end to end.

### Formatting and allocations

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
