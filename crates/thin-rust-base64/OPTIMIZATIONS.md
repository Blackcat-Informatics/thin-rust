<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-base64`

A write is one pass over the bytes. A read into a buffer is two passes over
the text: one checks and sizes it and one writes. See the [README](README.md)
for the items.

## Resources

No allocation. `Base64Decoder` holds one open group, so the caller reads a
text longer than its memory in pieces of any size. A stream offset is a
`usize`.

## Automatic

- Whole groups of three bytes are written as four characters with no branch
  for each byte.
- Whole groups of alphabet characters are read four at a time. White space,
  padding, faults and a group split between pieces are read byte by byte, with
  the same results.

## Opt-in

- Keep the output buffer. Size it with `encoded_len`, or with `n.div_ceil(4) * 3`
  for a piece of `n` bytes of text.
- Use `Base64Decoder` for text that is already in pieces, without joining it.

## Maximum throughput

Medians in nanoseconds for one call over 11 batches, with the least and the
greatest batch in brackets. Run `make bench CRATE=thin-rust-base64` to repeat
them. The build is the release bench profile with Rust 1.103.0 nightly
`47a8f579a` on x86-64 Linux and a Ryzen AI Max+ 395. The host ran other work
at a load average near 46, so read small differences as noise.

| Bytes | `encode_to_slice` | `decode_to_slice` | `Base64Decoder`, pieces of 4096 |
| --- | --- | --- | --- |
| 32 | 39 (38 to 63) | 116 (114 to 151) | 117 (109 to 123) |
| 4,096 | 3,405 (3,328 to 3,569) | 6,440 (4,517 to 8,136) | 6,624 (4,682 to 7,100) |
| 65,536 | 55,681 (53,932 to 78,870) | 108,083 (104,167 to 119,065) | 106,761 (100,879 to 127,427) |

## Minimum memory

The crate keeps a 256-byte table and a 64-byte alphabet in the executable. A
reader is a few words on the stack. Output takes four bytes of text for each
three bytes written and three bytes for each four characters read.

## Trade-offs

- A read checks the whole text before it writes, so a refusal leaves the output
  untouched. The cost is a second pass.
- There are no vector kernels. The crate has no unsafe code.
