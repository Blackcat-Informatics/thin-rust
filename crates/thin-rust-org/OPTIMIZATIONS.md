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
- The end lines of blocks are kept by name in a tree with one node for each byte, so a
  lookup follows the length of the name.
- A search for the end of a link description is not repeated in the same line. Every other
  search inside a line stops at the next bracket.
- The work grows linearly with the source.

## Opt-in

- Set `Limits::occurrences` from the memory that a document may use.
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
