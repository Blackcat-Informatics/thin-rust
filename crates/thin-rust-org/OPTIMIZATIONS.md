<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-org`

The reader makes one pass over the lines. It looks ahead for the last line of a drawer or
a block, and never past the next heading.

## Resources

`thin-rust-org` allocates one record for each event, each open heading and each task word.
The list of events can hold its old and its new storage together while it grows. No text is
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

- One event takes 72 bytes on a 64-bit target. The finished events of a document fill at
  most `Limits::occurrences` times that size, so a lower limit also lowers this memory.
  The storage of the list can be larger than its events.
- Each heading makes one lookup in an ordered map of the task words. The lookup compares
  the first word of the heading with some of these words, so `Limits::task_words` and
  `Limits::task_word_bytes` bound its work.

## Maximum throughput

No measurement against another reader is recorded. The function `parse` does all the work,
and a walk over the events only reads the list.

## Minimum memory

Read the source by the range of an event instead of copying it. The records of the
sections and the task words are freed when `parse` returns.

## Trade-offs

- The list of events is complete before the first one is returned, because a later refusal
  returns none.
- The body of a block is one event. A caller that needs its lines divides them itself.
- The general categories for tags outside ASCII come from tables in `thin-rust-regex`,
  which a program that calls `parse` contains.
