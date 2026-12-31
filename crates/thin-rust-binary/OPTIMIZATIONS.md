<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-binary`

## Resources

The caller supplies one event slot per emitted occurrence. The reader borrows all chunks and declarations, keeps a single cursor and allocates nothing.

## Automatic

The cursor stays in the last chunk accessed. A forward read visits each
boundary once. Integer reads consume up to eight bits from a byte at once.
Dependencies are looked up by binary search in the completed event prefix.

## Opt-in

Set a work allowance and supply a stop callback. Each chunk counted for
the input length, field declaration, occurrence, octet examined and chunk
boundary crossed costs one unit. Each lookup costs one plus the bit length
of the number of completed events. The stop callback runs on entry and
at each charge. The work allowance does not time the callback itself.

## Maximum throughput

Keep frequently accessed regions adjacent. Each reversal of traversal
can require another visit to the same chunk boundaries. Use a single
slice when the input is already contiguous.

## Minimum memory

Reuse the output buffer between calls. Use a region to validate a payload
extent without decoding or copying the payload. A region consumes one
event regardless of size.

## Trade-offs

All input chunks remain available for random access. The reader pays
for a length pass over chunk descriptors to reject incomplete runs before
reading their bytes. Many tiny chunks increase that cost. No throughput
comparison is claimed.
