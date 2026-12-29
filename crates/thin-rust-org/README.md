<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-org

Syntax events for Org documents, each with the bytes of the source that it covers. The
crate needs `alloc` and no standard library, forbids unsafe code and builds for
`wasm32-unknown-unknown`.

## Events

`parse` takes a source, the task words and the limits, and gives the events in document
order. The ranges of the events cover every byte of the source once, so their slices give
the source back, with its line endings, its indentation and its byte order mark. Lines end
with LF, CRLF or CR, and the last line may have no ending. A byte order mark at the start
is an event of its own and counts for nothing in recognition.

A line of one form is one event with its ending: a directive, a comment, the lines of a
drawer or a property drawer that frame or key it, the lines of a block or a dynamic block
that open or close it, each line inside a block and each line of a table.el table. Other
lines come in parts. The stars of a heading, the task word, the priority cookie, a
planning keyword, the bar of a table row, a list bullet, a counter and a checkbox each
cover the spaces and tabs after them, and the first part of a line covers its indentation.
Tags, links, citations and timestamps cover their own bytes. `Text` covers the rest.

A heading event gives the level, the range of the title and the index of the event of its
parent heading.

## Syntax

The crate reads headings with their task words, priority cookies, titles and tags,
planning lines, directives, comment lines, property drawers and generic drawers, table
rows, table.el tables, numeric and bullet list items, list counters, checkboxes, dynamic
blocks, opaque blocks, bracket links, attachment links, citations, and active and inactive
timestamps with simple repeaters. Everything else is text.

A drawer, a block or a dynamic block is one only when its end line stands before the next
heading. An opener without one is text. Links, citations and timestamps are read in text,
titles, table rows, list items and planning lines, not in comments, directives, property
drawers, blocks or table.el tables, and not inside the description of a link.

The crate evaluates nothing, checks no calendar date and writes no Org.

## Unproved forms

Two character sets of the profile are held until their origin is reviewed, and the crate
puts no other set in their place. A form that depends on one is read where either set
gives the same result and refused where it might not.

| Form | Held set | Read | Refused |
| --- | --- | --- | --- |
| Generic drawer | The word constituents of the Org mode syntax table | `LOGBOOK`, a property drawer elsewhere than its place, and names of `-` and `_` alone | Any other `:name:` line without a space or a tab, with an end line that would close it: `OrgError::UndecidedDrawerName` |
| Directive | The whitespace syntax of Emacs | A name of visible ASCII characters. A name with a space or a tab is no directive. | Any other name before a colon: `OrgError::UndecidedDirectiveName` |

A refusal gives the offset of the line and no events. A line that no set can make a
drawer stays text: one without an end line, one inside a drawer and one inside a block.

## Limits

`Limits` has no defaults, and a value equal to a limit is accepted.

- `length` is the number of bytes in the source.
- `occurrences` is the number of events.
- `level` is the number of stars of a heading.
- `task_words` is the number of task words that the caller gives.
- `task_word_length` is the number of bytes in one task word, which has at least one.

The call depth of the reader does not follow the input.

## Choices that the profile leaves open

A blank below is a space or a tab.

- Every form but a heading may be indented.
- The planning keywords are `CLOSED`, `DEADLINE` and `SCHEDULED`. The keyword that begins
  the line makes it a planning line, and a later keyword in it is text.
- A property drawer is named `PROPERTIES` and a logbook `LOGBOOK`, in any ASCII letter
  case, and so are `:end:`, `#+begin:`, `#+end:`, `#+begin_` and `#+end_`. The name of a
  block matches its end in any ASCII letter case and ends at a blank. Only blanks may
  follow an end line.
- A drawer does not open inside a drawer, nor a dynamic block inside a dynamic block.
  Whatever opens inside a drawer or a dynamic block ends before it does.
- The word of a property line ends at a blank, and a tab after it makes the line no
  property line.
- Blanks may stand between the stars, the task word, the priority cookie and the title.
  A task word is compared with the bytes up to the next space or the line end.
- A word of two colons alone is one empty tag.
- A directive's name ends at its first colon.
- A list bullet is `-`, `+` or an indented `*`, and a number is ASCII digits with `.` or
  `)`. A blank or the line end follows it.
- A checkbox is `[ ]`, `[-]`, `[X]` or `[x]`. A counter holds digits or one ASCII letter,
  with or without `start:`. A blank or the line end follows each.
- A table.el table begins at a border line, goes over the lines that begin with `|` or `+`
  and ends at the last border line among them. A border line begins and ends with `+` and
  holds only `+` and `-`, with at least one `-`.
- A link, a citation and a timestamp stand within one line.
- An attachment link is a bracket link whose path begins with `attachment:`.
- A citation is `[cite:` or `[cite/style:`, then a body without brackets that holds `@`
  before a key, then `]`.
- A timestamp is `<` or `[`, a date `dddd-dd-dd`, and either the closing bracket or a space
  and text without brackets before it. The repeater is the first word of that text of the
  form `+`, `++` or `.+`, digits and one of `h`, `d`, `w`, `m` or `y`.

## Example

```sh
cargo run --example thin-rust-org-portable
```
