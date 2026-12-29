<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-cbor`

## Resources

Borrow definite-length strings from the input. The reader holds one frame for
each open container and one buffer for joined chunks. Bound input, output,
depth, string size and events.

## Automatic

- A definite-length string is not copied. Text is checked once.
- The reader and the writer walk containers with a stack on the heap, which
  grows with the open containers and never with a claimed length.
- Map keys are compared in place, in the input or in the output. No key is
  copied.

## Opt-in

- `Mode::Deterministic` adds a check of each head and float and one comparison
  for each map key after the first.
- Admit only the tag numbers that you handle. The reader searches the list
  once for each tag.

## Maximum throughput

Reserve the output before writing and reuse it. Send definite-length strings: the
chunks of an indefinite-length string are copied into the buffer of the reader.

Run `make bench CRATE=thin-rust-cbor` for a generated array of 512 records.
Give the benchmark a path to measure a deterministic file of your own. It first
rewrites the file and fails unless the bytes are identical.

```sh
cargo bench --locked -p thin-rust-cbor --bench thin-rust-cbor-baseline -- FILE
```

The caller file is the bootstrap table file of IsoTrip, 28,838 bytes with SHA-256
`791842981115196a5b392cf7672b7301be4de96dc3d1b92ee150cf859cd4a4cd`. Each value is the
median of 25 batches, with the range in parentheses, in microseconds for the
whole document. Reading includes every event and no caller work.

| Operation | Caller file | 512 records, 27,645 bytes |
| --- | ---: | ---: |
| Read, lax | 385.57 (323.54 to 731.17) | 125.56 (76.06 to 226.23) |
| Read, deterministic | 306.76 (299.33 to 365.89) | 133.67 (96.55 to 186.00) |
| Read, deterministic, and write | 883.88 (639.69 to 996.58) | 285.01 (246.11 to 631.88) |

The build used Rust 1.101.0 (`4fe83d837`) and the bench profile on x86-64
Linux 7.3.8, with one thread. The load average of the host was near 37 during the
run. The ranges of the two modes overlap or lie close together, so the figures
do not rank the modes. They have no comparison with another implementation.

## Minimum memory

- Set `Limits::depth` to the depth of your format. A frame takes less than 100
  bytes, and one byte of hostile input can open one container.
- Set `Limits::string` to the longest string of your format. It also bounds the
  buffer for joined chunks.
- Drop the reader to release its buffers.

## Trade-offs

- An event borrows from the reader until the next call. Copy a string to keep
  it, or slice the input by the range of the event.
- The writer needs each length before the items and the keys in order. It holds
  no items back to count or sort them.
- The input is one slice in memory. The reader does not take it in parts.
- The crate has no unsafe code and no vector kernels.
