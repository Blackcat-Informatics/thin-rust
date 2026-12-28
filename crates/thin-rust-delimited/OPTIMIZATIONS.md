<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Delimited text in caller buffers

## Resources

Read CSV or TSV with caller storage and explicit limits. Size a whole field
before writing or stream its pieces to a fallible sink.

## Automatic

`Reader` borrows the input. Reading a field checks its grammar and UTF-8
and locates the following separator. A field with no doubled quote
decodes to a slice of the input, including a field with enclosing quotes.
The reader uses a 256-byte table to find the four control bytes of a
bare field. Opening a stream initializes the table once. Its size and
the space for counts and positions are independent of the number of rows.

## Opt-in

Use `lines` for plain lines. No field grammar runs on this path.
Choose `next_with` or `write_with` to poll a stop request during a scan.
Set the four ceilings in `Limits` before opening an untrusted input.

With fragmented input, use `StreamReader` and reuse one buffer for
unfinished fields. A complete field and ending in one chunk need no copy.
The scanner resumes at the next byte of a split field. It validates
UTF-8 once the spelling and ending are known.

## Maximum throughput

Use `raw` for unchanged fields. When a changed field needs a fresh spelling,
`Writer::prepare` counts the embedded quotes and reports the complete
destination size. Reserve that many bytes and call `Prepared::write`.
For a growing buffer, reserve the same amount and use `Prepared::emit`
to append the pieces directly. Use `try_emit` when appending can fail.
Only a value with embedded quotes needs
another search for those quotes.

## Minimum memory

Budget one input slice, one output field and one reusable scratch slice.
`Field::scratch_len` gives the required scratch for a decoded field.
The allocation test measures the calling thread from opening the reader
and writer through replay, a refusal and a plain line scan.

## Trade-offs

Keeping the input borrowed requires it to outlive the fields. Byte ranges
let a caller keep positions separately. The writer sizes before writing
so that a rejected field leaves the destination intact. A doubled quote
requires both decoding and validation of the resulting text.

Run `make bench CRATE=thin-rust-delimited` to measure a full scan with
decoding. Each batch reads 4,096 copies of a record with a quoted delimiter
and a doubled quote, 32 times. The benchmark prints all 15 batch times,
their median and their range.

### Native baseline

The release benchmark for version 0.1.0 uses one thread, 32 warmup reads
and 3,145,728 input bytes per batch. On an AMD Ryzen AI Max+ 395 with
94 GiB of RAM under Linux 7.3.8, the median is 20,892,158 ns per batch,
about 144 MiB/s. The range is 13,146,768 to 94,659,769 ns. Other tasks
share the machine. The compiler is `rustc 1.103.0-nightly` at `47a8f579a`
with Cargo `1.103.0-nightly` at `27b02cce6`, the default
`x86_64-unknown-linux-gnu` features and the release profile.

Batch times in nanoseconds, in run order.

```text
21575277 20813320 13272114 13459419 17185178
20892158 13146768 19912597 61223935 80034806
15233306 75444192 47930102 28619227 94659769
```

### Direct comparison with the field grammar of Isotrip

The donor is `token` and `append` in `isotrip-columnar` at
`79a7dffcd3e100f328057aa15587f5b85f3fd714`. Compare these with
`Reader::next_field`, `Field::decode`, `Writer::prepare` and
`Prepared::emit` in version 0.1.0. The caller on each side charges
a checked counter, owns the decoded strings and writes to a growing
byte vector. Both sides read the same nullable text and produce equal
bytes and rows. Neither side parses decimal or timestamp values.

The compiler, machine and target are as above. The comparison builds
the two libraries and one caller directly with `rustc --edition=2024 -O`.
The workspace lockfile has SHA-256
`e10e61c96423a005fc33c0c4634ee614b456c736b1cd79693ef6e9a1531e1e9f`.
The caller uses one thread pinned to logical CPU 9 with a 4 GiB memory
limit and no swap. Each of six rounds warms both paths and measures
41 pairs in alternating order. Each batch reads or writes the entire
input 16 times. The table gives median batch times in milliseconds
and the median and middle half of the 246 paired time ratios.

| Work | Donor | This crate | Crate time / donor time |
| --- | ---: | ---: | ---: |
| Read short fields | 27.994 | 26.988 | 0.978 (0.913–1.054) |
| Write short fields | 7.726 | 5.410 | 0.697 (0.634–0.729) |
| Read long fields | 5.999 | 5.347 | 0.885 (0.841–0.929) |
| Write long fields | 9.028 | 5.828 | 0.634 (0.565–0.696) |

Both files use commas, double quotes, LF, an empty bare null and a
retained initial mark. The short file has 4,096 rows and 144,383 bytes.
Its first field cycles over a marked letter, a comma, a quote and a
line break in text. Its second cycles over null, empty text and a tilde.
The remaining fields are `-3.92` and `1970-01-01T00:00:01Z`.
The long file has 512 rows and 342,418 bytes. Each row has 360 bytes
of plain text followed by the row number, a comma, a space and 300
copies of `x` in a quoted field. The middle half for short reads spans
parity. These measurements support no consistent speedup for that case.
