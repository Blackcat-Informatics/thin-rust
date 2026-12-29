<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-json-pointer`

Reading tokens is one pass over the pointer. Escaping or unescaping one token
is two passes over its bytes: one sizes it and one writes it. See the
[README](README.md) for the items.

## Resources

No allocation. `Tokens` holds one slice, so a pointer of any length is read
without storage. The caller holds the buffer for each name.

## Automatic

- A token without `~` or `/` is copied with no escape test per byte.
- The validation pass in `Tokens::new` runs before the first token, so a
  refused pointer yields no token.

## Opt-in

- Size a name with `encoded_token_len` or `decoded_len` before you reserve
  its buffer.
- Keep one buffer and reuse it for each token of a pointer.

## Maximum throughput

Run `make bench CRATE=thin-rust-json-pointer` to repeat the measurements. The
benchmark reads a seven-token pointer, encodes a ten-byte name and decodes a
four-byte escaped token, each as the median of 11 batches. Rust 1.103.0 nightly
`47a8f579a`, x86-64 Linux, Ryzen AI Max+ 395, load average near 46 during the run.

| Operation | Median ns | Min to max ns |
| --- | ---: | ---: |
| Validate and read seven tokens | 108.8 | 65.0 to 145.4 |
| Encode a ten-byte name | 52.1 | 40.2 to 67.5 |
| Decode a four-byte escaped token | 12.4 | 10.8 to 19.1 |

These figures carry the spread of a loaded host and have no comparison with
another implementation.

## Minimum memory

No memory beyond the caller's buffers. A `Tokens` value is one slice reference.

## Trade-offs

- A pointer is validated in full before the first token. The cost is one pass
  over the pointer, and the gain is that no token is yielded from a refused
  pointer.
- The crate has no unsafe code and no vector kernels.
