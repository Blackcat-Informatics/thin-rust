<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Delimited text in caller buffers

## Automatic

`Reader` borrows the input. Reading a field checks its grammar and UTF-8
and locates the following separator. A field with no doubled quote
decodes to a slice of the input, including a field with enclosing quotes.
The reader keeps counts and positions independent of the number of rows.

## Opt-in

Use `lines` for plain lines. No field grammar runs on this path.
Choose `next_with` or `write_with` to poll a stop request during a scan.
Set the four ceilings in `Limits` before opening an untrusted input.

## Maximum throughput

Use `raw` for unchanged fields. When a changed field needs a fresh spelling,
`Writer::prepare` counts the embedded quotes and reports the complete
destination size. Reserve that many bytes and call `Prepared::write`.
For a growing buffer, reserve the same amount and use `Prepared::emit`
to append the pieces directly. Only a value with embedded quotes needs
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
94 GiB of RAM under Linux 7.3.8, the median is 17,356,518 ns per batch,
about 173 MiB/s. The range is 13,271,669 to 47,267,676 ns. Other tasks
share the machine. The compiler is `rustc 1.103.0-nightly` at `47a8f579a`
with Cargo `1.103.0-nightly` at `27b02cce6`, the default
`x86_64-unknown-linux-gnu` features and the release profile.
The allocation probe records zero allocation calls and zero bytes
requested, retained or added to peak live memory for its replay case.

Batch times in nanoseconds, in run order.

```text
18381558 19828125 47267676 13271669 17356518
23591384 17068186 21314992 16168123 14561700
15202642 15560581 19938562 31610617 15191862
```

### Paired measurements

On the same machine, a single thread on logical CPU 9 alternates between
two implementations in one release executable. Four series of 15 batches
each give the following medians and ranges in milliseconds. Each series
warms up both paths before timing.

| Work per batch | Reference | With this crate |
| --- | --- | --- |
| Decode and count the bytes in the baseline fields | 30.21 (25.08–41.72) | 14.40 (11.40–23.53) |
| Read a typed table eight times | 19.24 (15.30–32.64) | 15.57 (11.09–18.86) |
| Write and reopen the same table eight times | 32.23 (21.53–39.64) | 29.69 (22.37–47.89) |

The field comparison uses `purrdf-core` 5.1.3 with its RFC 4180 reader.
The table comparison uses the field grammar of `isotrip-columnar` at
`79a7dffcd3e100f328057aa15587f5b85f3fd714`. Each of 4,096 rows holds
text, nullable text, a decimal and a UTC instant. The file occupies
144,383 bytes. Both paths produce identical bytes and values.

The table result includes the binding. It borrows the decoded fields,
checks the decimal spelling on the borrowed text and appends to reserved
output through `Prepared::emit`. Keeping the temporary strings for decimal
validation makes the write and reopen workload slower than the reference.
The table result therefore applies to the complete binding and does not
measure the writer alone.
