<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-markdown`

The reader makes two passes. The first finds the blocks and the link reference
definitions, and the second reads the inlines of each leaf block.

## Resources

The first pass holds one record for each block and one for each line that a leaf
block keeps, in flat lists. The document holds one record for each node, in blocks of
1,024 records. The first block grows as a vector does. Once it is full, a growing
document copies no node, and it has room for less than one block of nodes that it does
not use. Only the text that differs from the source is copied. It contains no unsafe code. The caller limits the length,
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

The documents are those of the Markdown benchmark. `fresh` is `parse_in` with a new
`Scratch`, which is what `parse` does. `prepared` is `parse_in` with a `Scratch` that has
read the same document before. `One list` is the same reader with the nodes in one
contiguous list, which doubles when it is full.

The allocation probe of the benchmark counts one call. The peak is the most bytes of the
call that are live at once. For a fresh call this includes the `Scratch`. A prepared call
adds the bytes of the document to a `Scratch` that is already live, so a caller needs room
for both: the document and the bytes kept by `Scratch`. For the large document the sum is
6,558,856 bytes, the same as the fresh peak. The probe counts a
resize as if it took place where the storage stands. When the allocator moves the
storage, the old bytes are live during the copy and are not in these figures. With one
list that can be all of the nodes, and with blocks it is at most the first block.

| Document | Allocations and resizes, fresh, one list to blocks | Prepared, one list to blocks | Peak bytes, fresh, one list to blocks | Document bytes, one list to blocks | Kept by `Scratch` |
| --- | ---: | ---: | ---: | ---: | ---: |
| Short note, 81 bytes | 23 + 4 to 24 + 4 | 3 + 2 to 4 + 2 | 4,960 to 4,984 | 1,992 to 2,016 | 2,968 |
| 1,000 references and 1,000 definitions, 84,450 bytes | 26 + 74 to 38 + 74 | 3 + 3 to 15 + 3 | 1,572,952 to 1,335,768 | 1,096,000 to 858,816 | 476,952 |
| Table of 2,000 rows, 38,024 bytes | 19 + 35 to 39 + 34 | 2 + 25 to 22 + 24 | 2,180,960 to 1,395,296 | 2,113,536 to 1,327,872 | 67,424 |
| 100 nested lists of 20 items, 61,100 bytes | 16 + 30 to 28 + 31 | 1 + 2 to 13 + 3 | 2,300,968 to 1,577,128 | 1,510,656 to 786,816 | 790,312 |
| Large document, 412,000 bytes | 22 + 38 to 89 + 41 | 2 + 13 to 69 + 16 | 8,308,872 to 6,558,856 | 6,340,608 to 4,590,592 | 1,968,264 |
| Unfinished delimiters, 68,000 bytes | 16 + 74 to 17 + 74 | 1 + 1 to 2 + 1 | 2,307,392 to 2,307,416 | 256 to 280 | 2,307,136 |

The times are for a parse and a walk that visits each event and reads its text or
destination, on one thread of an AMD Ryzen AI Max+ 395 with Rust 1.103.0-nightly, the
portable build and the allocator of glibc. Each is the median of 41 runs with its median
absolute deviation. The runs of the two forms alternate. Other work ran on the computer.

| Document | Fresh, one list | Fresh, blocks | Prepared, one list | Prepared, blocks |
| --- | ---: | ---: | ---: | ---: |
| Short note | 4.49 µs ± 0.59 | 4.39 µs ± 0.49 | 3.57 µs ± 0.30 | 3.77 µs ± 0.23 |
| References | 2.23 ms ± 0.21 | 2.39 ms ± 0.24 | 1.44 ms ± 0.16 | 1.56 ms ± 0.19 |
| Table | 2.28 ms ± 0.20 | 2.60 ms ± 0.19 | 2.60 ms ± 0.32 | 3.03 ms ± 0.37 |
| Nested lists | 1.44 ms ± 0.16 | 1.42 ms ± 0.13 | 1.22 ms ± 0.12 | 1.26 ms ± 0.13 |
| Large document | 9.11 ms ± 0.87 | 10.87 ms ± 0.95 | 7.90 ms ± 1.22 | 10.10 ms ± 1.53 |
| Unfinished delimiters | 0.62 ms ± 0.13 | 0.65 ms ± 0.15 | 0.52 ms ± 0.04 | 0.53 ms ± 0.06 |

The reader of unfinished delimiters takes twice the instructions for twice the source,
up to 272,000 bytes. In WebAssembly its time also grows about in step with the source,
up to 200,000 bytes.

## Minimum memory

`Document` holds the nodes and the decoded text. The records of the first pass are
freed when `parse` returns. With `parse_in` they stay in the `Scratch`, which has room
for the largest document that it served: `Scratch::capacity_bytes` counts it, and
`release_capacity` gives it back. Its lifetime depends on the source, which it does not copy.

## Trade-offs

- The blocks save memory and cost time. A parse with one walk takes 3% to 6% more
  instructions than with one list for a document with many nodes, and the walk alone
  takes 9% to 12% more. Each block is an allocation. A document of less than one block
  takes one allocation and 24 bytes more on a 64-bit target and saves nothing. glibc
  also gives the freed blocks back to the system after each document, so the next one
  takes them again: about 1,000 page faults for the large document in place of about 100.
  The median time of that document is then 19% higher fresh and 28% higher prepared.
  With `MALLOC_MMAP_THRESHOLD_` and `MALLOC_TRIM_THRESHOLD_` set high, both forms have
  almost no faults and the median time of the large document is 7% above that of one list.
- The document is whole before the first event, because a definition at the end of the
  source can make a link at its start.
- The events can repeat a destination for every link that uses it. A writer that
  copies it each time should limit its own output.
- The fold table takes 24 KiB in a program that calls `parse`.
