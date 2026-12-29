<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-mime-transfer`

Reads and writes go straight between the caller's slices. The Base64 work runs in
`thin-rust-base64`.

## Resources

Every operation takes caller slices. The crate allocates nothing, keeps no
state between calls and contains no unsafe code.

## Automatic

- A body is written one full line at a time, directly into the output.
- `Foreign::Refuse` passes the whole body to the Base64 reader.
- `Foreign::Ignore` reads the runs between ignored characters in pieces of
  256 characters.

## Opt-in

- `base64_body_encoded_len` needs only the number of bytes, so a caller can size
  a buffer before it holds the data.
- `decode_base64_body` checks the body before it writes. A caller that has a
  large enough buffer calls it without `base64_body_decoded_len`, which
  would repeat the check.

## Maximum throughput

No speed measurement is recorded for this crate. Choose `Foreign::Refuse` where
the message rules allow it: that path copies nothing through an intermediate
buffer.

## Minimum memory

`Foreign::Ignore` holds 192 bytes on the stack. Every other operation holds
only the caller's slices.

## Trade-offs

- A read checks the whole text before it writes. `Foreign::Ignore` decodes the
  text twice, and the Base64 reader checks each piece before it writes it. This
  gives an exact length in a refusal and leaves the output untouched.
- A body is read from one complete slice. Feed `Base64Decoder` of
  `thin-rust-base64` directly when a body arrives in pieces.
