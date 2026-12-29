<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-mime`

The reader borrows every name, value and body from the message and copies none.

## Resources

The reader allocates nothing and contains no unsafe code. It takes the storage
for open entities from the caller, one `Open` for each level of nesting.

## Automatic

- `thin-rust-byte-search` finds line ends. A line that does not begin with two
  hyphens is not compared with a boundary.
- The end of a body that is found once also ends the entities around it, so a
  message that is cut short inside many parts is not read again.

## Opt-in

- Lend the same `Open` slice to the reader of the next message.
- Stop the iterator after the part that is wanted. The rest is not read.
- Skip `ContentType::parse` for fields that the caller does not use. The reader
  parses the two fields it needs.

## Maximum throughput

No speed measurement is recorded for this crate. Work grows with the length of
the message, and a line that begins with two hyphens is compared with each open
boundary. A smaller `Open` slice bounds that comparison.

## Minimum memory

The reader and one `Open` for each level are the only working memory.

## Trade-offs

- The reader needs the complete message in one slice. This gives borrowed bodies
  and exact offsets, and a caller with a stream collects the message first.
- A second Content-Type is refused, because readers that choose different ones see
  different parts.
