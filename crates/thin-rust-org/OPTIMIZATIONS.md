<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-org`

The reader makes one pass over the lines. It looks ahead for the last line of a drawer or
a block, and never past the next heading.

## Resources

`parse` allocates one record for each event, each open heading and each task word.
The list of events can hold its old and its new storage together while it grows.
`Reader::visit` allocates no list: it holds a record for each open heading and each task
word. No text is
copied: each event has a range of the source. The crate contains no unsafe code. The caller
limits the bytes of the source, the events, the heading level, the task words and the bytes
of a task word, and the crate sets no default.

## Automatic

- The last line of each kind of block, the end line of a drawer and the closing brackets
  of a line are remembered, so openers without an end do not repeat a search.
- A search for a line ending or a bracket uses `thin-rust-byte-search`.

## Work bound

A step is one byte that a loop passes, where the length of the loop grows with the
input; comparisons with fixed spellings and lookups bounded by `Limits` are constant for
each line or bracket. Each search ahead resumes after the place where the last one of its
kind stopped, so a line is split at most seven times (its own turn, one search for each of
the three kinds of block, the drawer end, the table border and the property check) by three
loops, its stars are counted in five of these, the drawer, border and property searches
add four loops, and the forms of its own turn take at most seventeen, which gives
7 × 3 + 5 + 4 + 17 = 47 steps for each byte of an accepted source.

The parts of these numbers are:

- Three loops of a split: the search for the line ending, the leading blanks and the
  trailing blanks.
- Four loops of the searches ahead: the drawer name, the two passes of the table border
  test and the first word of a property line.
- Seven loops of a heading: the blanks between its parts, the end of the task word, the
  first trim of the title, the start of the last word, the trim before the tags, the tag
  characters and the colons between tags.
- Ten loops inside a line: the opening bracket; the closing `]`, `]]`, `>` and the colon
  of a citation style; the path of a link; and in a timestamp the blanks, the end of a
  word, the repeater test and the day word test.
- Seventeen loops of a turn: the seven of a heading and the ten inside the line. A list
  item has the same number: the digits of its marker, the blanks before the counter, the
  blanks before the checkbox, the closing `]` of the counter, the digits of the counter
  and the two passes of the table border test, then the ten inside the line. No other
  line takes more.

## Opt-in

- Use `Reader::visit` when you need no list, such as for an index of links. Keep the reader
  for the next document. Its storage follows the nesting of the headings and not the number
  of events.
- One event takes 72 bytes on a 64-bit target. The finished events of a document fill at
  most `Limits::occurrences` times that size, so a lower limit also lowers this memory.
  The storage of the list can be larger than its events.
- Each heading makes one lookup in a sorted list of the task words. The lookup compares
  the first word of the heading with some of these words, so `Limits::task_words` and
  `Limits::task_word_bytes` bound its work.

## Maximum throughput

The function `parse` does all the work, and a walk over the events only reads the list.
No measurement against another reader is recorded.

Measured on the portable build of the Org benchmark's documents, one thread, 41 rounds.
`before` is `parse` on `main`; `collected` is `parse` on the new crate; `fresh visit` and
`prepared visit` are `Reader::visit` with a new reader and with a reader that has
visited the same document before. Each visit sums the parts of its events, as a caller
of an index would. Deviations are the median absolute deviation of the samples.

| Document | Before | Collected | Fresh visit | Prepared visit | Allocations (before, collected, fresh, prepared) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Short note, 93 bytes | 1,000 ns ± 66 | 929 ns ± 57 | 663 ns ± 77 | 530 ns ± 42 | 3, 3, 2, 0 |
| Wide outline, 205,000 bytes | 1,387,068 ns ± 85,777 | 1,368,159 ns ± 48,959 | 1,138,826 ns ± 23,809 | 1,137,496 ns ± 13,190 | 3, 3, 2, 0 |
| Deep outline, 207,500 bytes | 1,271,082 ns ± 90,217 | 1,355,430 ns ± 80,517 | 1,187,015 ns ± 53,827 | 1,181,435 ns ± 46,159 | 3, 3, 2, 0 |
| Dense links, 248,000 bytes | 1,377,199 ns ± 396,828 | 1,119,246 ns ± 195,803 | 1,011,599 ns ± 202,033 | 961,032 ns ± 166,556 | 2, 2, 1, 0 |
| Late refusal, 248,018 bytes | 1,235,473 ns ± 140,306 | 1,289,572 ns ± 124,525 | 1,361,339 ns ± 92,768 | 1,356,640 ns ± 92,426 | 2, 2, 1, 0 |

A visit makes no allocation while the heading capacity that its reader kept covers the
document. A later heading, or deeper nesting than any document read before, can allocate
the capacity it needs. The zero-allocation results above are for the repeated benchmark
documents, whose headings the reader had already seen. The time difference is small:
the visit is within the spread of `parse` on the wide and deep outlines and on the
dense links, and it is slower on the late refusal, where the visit gives its events
before the refusal and `parse` gives none. The visit is not a time improvement on this
host; it is an allocation and retained-storage improvement.

After one document the reader keeps 160 bytes of capacity on the note and the wide
outline, 1,120 on the deep outline and 96 on the dense-link and late-refusal documents.


## Minimum memory

Read the source by the range of an event instead of copying it. The records of the
sections and the task words are freed when `parse` returns. A `Reader` keeps them:
`capacity_bytes` counts both, and `release_capacity` gives back those of the headings.

## Trade-offs

- The list of `parse` is complete before the first event is returned, because a later
  refusal returns none. A visitor gets each event at once and must discard its result when
  the source is refused later.
- The body of a block is one event. A caller that needs its lines divides them itself.
- The general categories for tags outside ASCII come from tables in `thin-rust-regex`,
  which a program that calls `parse` contains.
