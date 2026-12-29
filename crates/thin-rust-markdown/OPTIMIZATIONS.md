<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-markdown`

The reader makes two passes. The first finds the blocks and the link reference
definitions, and the second reads the inlines of each leaf block.

## Resources

The reader holds one record for each block, line and node, and copies only the text that
differs from the source. It contains no unsafe code. The caller limits the length,
the nesting, the definitions and the nodes.

## Automatic

- A paragraph whose lines stand together in the source is read there. Only one with
  prefixes, indentation or other line endings between its lines is joined in a buffer,
  which the leaf blocks share.
- The work grows close to linearly with the source, also for unfinished links, tags,
  comments and code spans, long delimiter runs and deep nesting. A search that failed is
  not repeated in the same text. Each line passes the containers that it continues one
  by one, so the work also grows with the nesting, which `Limits::depth` bounds.
- A link that names a definition refers to it, so a long destination is stored once
  however often it is used.

## Opt-in

- Set `Limits::nodes` from the memory that a document may use. One node takes
  64 bytes on a 64-bit target.
- Take the byte range of an event and read the source when the text as written is
  enough.
- Give `parse` a lookup that is fast for unknown names. It runs once or twice for each
  `&name;` in the text.

## Maximum throughput

No comparison with another reader is recorded. The function `parse` does all the work,
and a walk over the events only reads the nodes.

## Minimum memory

`Document` holds the nodes and the decoded text. The records of the first pass are
freed when `parse` returns. Its lifetime depends on the source, which it does not copy.

## Trade-offs

- The document is whole before the first event, because a definition at the end of the
  source can make a link at its start.
- The events can repeat a destination for every link that uses it. A writer that
  copies it each time should limit its own output.
- The fold table takes 24 KiB in a program that calls `parse`.
