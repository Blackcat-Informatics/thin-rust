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
- Use `encode_url_to_slice` and `decode_url_to_slice` for the URL-safe form,
  instead of replacing characters and padding around the standard one.

## Maximum throughput

Medians in nanoseconds for one call over 11 batches, with the least and the
greatest batch in brackets. Run `make bench CRATE=thin-rust-base64` to repeat
them. The build is the release bench profile with Rust 1.103.0 nightly
`47a8f579a` on x86-64 Linux and a Ryzen AI Max+ 395. The host ran other work
at a load average between 34 and 43, so read small differences as noise.

| Bytes | `encode_to_slice` | `decode_to_slice` | `Base64Decoder`, pieces of 4096 |
| --- | --- | --- | --- |
| 32 | 39 (37 to 40) | 122 (118 to 127) | 123 (116 to 128) |
| 4,096 | 3,424 (3,387 to 3,604) | 6,909 (6,762 to 8,671) | 8,405 (7,049 to 9,363) |
| 65,536 | 55,508 (54,753 to 57,151) | 131,753 (97,895 to 139,426) | 106,367 (93,376 to 108,926) |

The URL-safe form, from the same run:

| Bytes | `encode_url_to_slice` | `decode_url_to_slice` |
| --- | --- | --- |
| 32 | 40 (39 to 43) | 72 (72 to 79) |
| 4,096 | 3,458 (3,429 to 3,498) | 6,934 (6,856 to 7,156) |
| 65,536 | 55,366 (53,328 to 57,767) | 102,061 (93,476 to 105,434) |

## Minimum memory

The crate keeps a 256-byte table and a 64-byte alphabet in the executable for
each form that a program uses. A
reader is a few words on the stack. Output takes four bytes of text for each
three bytes written and three bytes for each four characters read.

## Trade-offs

- A read checks the whole text before it writes, so a refusal leaves the output
  untouched. The cost is a second pass.
- There are no vector kernels. The crate has no unsafe code.
