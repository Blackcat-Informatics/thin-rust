<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-org`

The reader takes one line after another and looks ahead only for the line that closes an
opener.

## Resources

The reader holds one record for each event and, while it reads, one for each open heading
level and each end line of a block up to the next heading. It copies no text and contains
no unsafe code. The caller limits the length, the events, the heading level and the task
words.

## Automatic

- A search for an end line keeps what it found, so that many openers without one read the
  lines after them once.
- The end lines of blocks are kept in a list sorted by name, with the names left in the
  source. A block opener finds its end line with a binary search.
- A search for the end of a link description is not repeated in the same line. Every other
  search inside a line stops at the next bracket.
- The work grows linearly with the source, apart from the sort and the searches of the
  block end lines, which add a factor of the logarithm of their number.

## Opt-in

- Set `Limits::occurrences` and `Limits::length` from the memory that a document may use.
  The first bounds the events, and the second the lines that can end a block. Such a line
  has at least seven bytes, and its record holds three offsets.
- Give only the task words that the documents use. Each heading is compared with all.

## Maximum throughput

No comparison with another reader is recorded. The function `parse` does all the work.

## Minimum memory

The events hold ranges, not text, and do not borrow the source.

## Trade-offs

- The events of a document are whole before `parse` returns, so a refusal late in a
  source gives none of them.
- Each character of a tag outside `_@#%` is searched in four tables of general
  categories.
