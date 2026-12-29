<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# First-match byte search

## Resources

Borrow a byte slice to find the first delimiter or member of a reusable byte class. Uses constant working space and allocates nothing.

## Automatic

Single-byte and two-byte searches examine a slice shorter than 32 bytes
one byte at a time. Longer slices check four eight-byte words per block.
The first matching word and byte give the offset in slice order. A final
partial block is checked byte by byte. The byte-class search checks each
byte against the caller's table. The input length bounds the work.

## Opt-in

Use `find_byte_in` when a caller defines the byte class. Build its table once
and borrow it for repeated searches.

## Maximum throughput

Use `find_byte` or `find_byte2` when the delimiter has one or two possible
values. Run `make bench CRATE=thin-rust-byte-search` to measure these operations
with a match near the start, a match at the end and no match. The benchmark
prepares an offset slice for each length, checks the expected result and
prints the individual batch latencies and their median and range.

## Minimum memory

The single-byte and two-byte searches take the needles by value. The class
search borrows the membership table and uses no other buffer.

## Trade-offs

Use `find_byte2_or_below` for a pair of delimiters and a range starting
at zero. A single pass checks all three conditions in blocks of 32 bytes.
A match or partial block needs a scalar search to return the first offset.
Use a byte class for less regular sets or frequent matches in short text.

The same forward search runs on native hosts and WebAssembly. Each call
returns one match. To find the next match, pass the remaining slice and
account for its starting offset.

### Isotrip line framing

The comparison uses Isotrip at `ec3b47cd06e97064260b25eab8b2c5dc460a9149`
and keeps its production reader and writer. Each build changes the two
scanner calls only. PurRDF 5.1.5 is the incumbent. The scalar comparison
uses the byte-by-byte search in thin-rust at
`cf763c930bb2a255571ca441dbc153555323b850`. The grouped scan checks
32 bytes per iteration. The Isotrip comparison lockfile has SHA-256
`2842796fb30d6c62248163bb09c6008bebb1096d327bfaa834f23566258c2b99`.

A short batch consumes or produces 32,768 records at 32 bytes each. A
long batch uses 512 records at 8,192 bytes each. Reads alternate CRLF
and LF and borrow the payload. Writes encode an ASCII string as JSON
and drain the line to an in-memory sink. Each batch checks record counts
or total output bytes. Fixture setup and process or module startup
precede timing.

The release builds use `rustc 1.103.0-nightly` at `47a8f579a` and Cargo
`1.103.0-nightly` at `27b02cce6` with `RUSTFLAGS=-D warnings` and the
default features of each target. One thread runs on logical CPU 9 of
an AMD Ryzen AI Max+ 395 with 93 GiB RAM under Linux 7.3.8. The native
target is `x86_64-unknown-linux-gnu`. Native measurements rotate the
provider order across four processes per provider and use nine timed
batches per process after warmup. WebAssembly uses
`wasm32-unknown-unknown` and Node 27 with V8 15.6. It rotates the order
within one process and measures 15 warmed batches per provider.

Times are median microseconds per batch with observed minimum and
maximum in parentheses. Other jobs share the host.

| Target and work | PurRDF | Scalar | Grouped |
| --- | ---: | ---: | ---: |
| Native short read | 1,555 (695–2,284) | 1,322 (562–1,797) | 1,033 (471–1,586) |
| Native long read | 338 (256–565) | 2,150 (1,245–3,048) | 477 (299–753) |
| Native short write | 2,950 (1,403–4,193) | 2,879 (1,405–3,991) | 2,331 (1,289–3,786) |
| Native long write | 1,119 (749–1,641) | 2,596 (1,162–4,900) | 623 (426–960) |
| WebAssembly short read | 2,692 (1,613–6,053) | 2,671 (1,844–4,120) | 1,926 (1,158–3,698) |
| WebAssembly long read | 1,428 (923–2,059) | 2,806 (1,788–4,497) | 1,074 (691–1,550) |
| WebAssembly short write | 6,446 (4,734–12,201) | 7,140 (5,118–11,827) | 7,538 (4,526–9,965) |
| WebAssembly long write | 6,895 (5,515–8,716) | 10,318 (8,901–13,683) | 5,625 (4,550–9,417) |

The grouped scan reduces median long-batch time against the scalar
path on both targets. PurRDF retains a lower native long-read median.
The short-write results on WebAssembly overlap widely.
