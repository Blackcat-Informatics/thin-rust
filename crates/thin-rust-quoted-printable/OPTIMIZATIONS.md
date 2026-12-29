<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-quoted-printable`

The codec makes one pass over its input and writes each output unit once. The
length query and the write share one function, so they cannot disagree.

## Resources

Every operation takes caller slices. The crate allocates nothing, keeps no
state between calls and contains no unsafe code.

## Automatic

- Each encoded line is at most 76 characters, and a soft break is inserted
  before an escape that would pass that limit, so no escape is split.
- A CRLF in the input is copied as a hard break without a lookup.

## Opt-in

- Call `encoded_len` or `decoded_len` before a write to size a buffer. Both
  return the length the matching write produces.

## Maximum throughput

No speed measurement is recorded for this crate yet. A measurement records
the workload, the machine, the compiler, the profile and the comparison, as
the measurement guide requires, before any speed claim is made.

## Minimum memory

The codec needs only the caller's input and output. It holds no buffer of its
own, so its working memory is the stack frame of one call.

## Trade-offs

- The codec refuses lowercase hex, a bare line feed and any non-printable
  literal byte. A decoder that accepts them would be more lenient, and a
  caller that needs that leniency must normalize its input first.
- Decoding is one pass over a complete text. A reader of text that arrives in
  pieces must hold its input until the text is complete; a streaming decoder
  is not part of this crate yet.
