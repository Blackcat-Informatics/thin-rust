<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-markdown`

The reader makes two passes. The first finds the blocks and the link reference
definitions, and the second reads the inlines of each leaf block.

## Resources

The first pass holds one record for each block and one for each line that a leaf
block keeps, in flat lists. The document holds one record for each node. Only the text
that differs from the source is copied. It contains no unsafe code. The caller limits the length,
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
- Keep one `Scratch` and call `parse_in` for each of many documents. The lists of the
  first pass, the joined text and the delimiters then use the storage of the document
  before.
- Give `parse` a lookup that is fast for unknown names. It runs once or twice for each
  `&name;` in the text.

## Maximum throughput

The function `parse` does all the work, and a walk over the events only reads the nodes.
No comparison with another reader is recorded.

Measured on the portable build with the Markdown benchmark's documents, one thread,
41 rounds. The walk visits each event and reads its text or destination. `before` is
`parse` on `main`; `fresh` is `parse_in` with a new `Scratch`; `prepared` is `parse_in`
with a `Scratch` that has read the same document before. Deviations are the median
absolute deviation of the samples. Retained bytes are those of the document, measured
by the allocation probe.

| Document | Before | Fresh | Prepared | Allocations (before, fresh, prepared) | Retained bytes, before to now |
| --- | ---: | ---: | ---: | ---: | ---: |
| Short note, 81 bytes | 5,654 ns ± 99 | 4,609 ns ± 57 | 3,628 ns ± 29 | 36, 23, 3 | 2,248 to 1,992 |
| 1,000 references and 1,000 definitions, 84,450 bytes | 3,111,527 ns ± 163,905 | 2,458,536 ns ± 118,006 | 2,340,660 ns ± 187,824 | 14,019, 26, 3 | 1,122,304 to 1,096,000 |
| Table of 2,000 rows, 38,024 bytes | 3,368,919 ns ± 193,734 | 2,524,194 ns ± 212,134 | 2,437,946 ns ± 249,233 | 8,017, 19, 2 | 2,113,536 to 2,113,536 |
| 100 nested lists of 20 items, 61,100 bytes | 2,967,911 ns ± 153,846 | 1,958,891 ns ± 57,418 | 1,913,993 ns ± 62,649 | 17,912, 16, 1 | 1,048,576 to 1,510,656 |
| Large document, 412,000 bytes | 13,931,952 ns ± 959,861 | 10,481,985 ns ± 836,124 | 10,267,242 ns ± 1,050,718 | 60,013, 22, 2 | 8,585,216 to 6,340,608 |
| Unfinished delimiters, 68,000 bytes | 872,164 ns ± 130,936 | 911,303 ns ± 161,315 | 865,364 ns ± 84,058 | 19, 16, 1 | 256 to 256 |

The large document holds 2.2 MB less after the change, and the reference-heavy document
holds 26 KB less. The nested-list document holds 462 KB more; the measurement does not
establish why, and it is an open trade-off. The fresh and prepared forms are faster
than `main` on the note, the references, the table, the nested lists and the large
document. On the unfinished-delimiter document the three forms are within their spread.

Each parse allocates far fewer times: the table document makes 2 allocations prepared
against 8,017 before. The delimiter document was measured only at 68 KB; no scaling
claim is made for it.

Capacity that the `Scratch` keeps between documents, after the largest of these: 2,968
bytes for the short note, 476,952 for references, 67,424 for the table, 790,312 for the
nested lists, 1,968,264 for the large document and 2,307,136 for the delimiters.


## Minimum memory

`Document` holds the nodes and the decoded text. The records of the first pass are
freed when `parse` returns. With `parse_in` they stay in the `Scratch`, which has room
for the largest document that it served: `Scratch::capacity_bytes` counts it, and
`release_capacity` gives it back. Its lifetime depends on the source, which it does not copy.

## Trade-offs

- The document is whole before the first event, because a definition at the end of the
  source can make a link at its start.
- The events can repeat a destination for every link that uses it. A writer that
  copies it each time should limit its own output.
- The fold table takes 24 KiB in a program that calls `parse`.
