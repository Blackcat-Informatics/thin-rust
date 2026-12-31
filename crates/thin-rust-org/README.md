<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-org

Syntax events for Org documents, each with the bytes of the source that it covers. The
crate needs `alloc` and no standard library, forbids unsafe code and builds for
`wasm32-unknown-unknown`.

This README defines the profile of Org that `parse` reads: the forms, their spellings and
what the reader refuses. A spelling that the profile leaves undecided is refused. The
crate writes no Org, evaluates nothing and checks no calendar.

## Build and test

```sh
cargo test --locked -p thin-rust-org
cargo clippy --locked -p thin-rust-org --all-targets -- -D warnings
cargo check --locked -p thin-rust-org --lib --target wasm32-unknown-unknown
cargo run --locked -p thin-rust-org --example thin-rust-org-portable
```

## Events

`parse` returns a list of `Event` values. Their ranges cover every byte of the source
once, in order, so the slices together are the source.

- Headings, planning lines, table rows and list items have an event for each part, and
  links, citations and timestamps are read in the rest of the line. They are read in
  plain text too.
- Directives, comments, property lines, table rules and the first and last lines of
  drawers and blocks are one event for the whole line. The ranges inside its kind give
  the name and the value.
- The body of a block is one event, and so is a table.el table.
- Everything else is `EventKind::Text`: words, indentation, the blanks between forms and
  line endings. A text event ends with its line.
- `EventKind::Heading` has the level, the range of the title and the position of the
  parent in the list of events.

## Read without a list

`Reader::new` checks the task words once, and `Reader::visit` gives the events of a
document to a visitor, in the same order and with the same content as `parse`. The
position of a parent counts the events of that document from zero. One reader serves one
document after the other under the same limits.

- The events are provisional until `visit` returns `Ok`. The source can be refused after
  some of them, so discard what the visitor made of them when it returns
  `VisitError::Input`. `parse` does that and returns no events.
- An error of the visitor ends the visit at once and comes back unchanged as
  `VisitError::Visitor`.
- The reader keeps the index of the task words and the storage of the open headings, and
  nothing of a document. `capacity_bytes` counts both. `release_capacity` gives back the
  storage of the headings.

## Limits

`Limits` has five fields and no defaults. Each value is inclusive.

| Field | Counts | Refusal |
| --- | --- | --- |
| `source_bytes` | bytes of the source | `SourceTooLong` |
| `occurrences` | events | `TooManyOccurrences` |
| `heading_level` | stars of a heading | `HeadingTooDeep` |
| `task_words` | words in the caller's list | `TooManyTaskWords` |
| `task_word_bytes` | bytes of one task word | `TaskWordTooLong` |

A task word without bytes is refused with `EmptyTaskWord`.

`OrgError::offset` gives the byte offset of the input that caused a refusal. For the
three refusals of the task words it is the position in the caller's list. A
refusal by `parse` comes without events.

The error is the one that comes first in the order of the events. The text before a form
is an event before it, so a source that is over `occurrences` with that text gets
`TooManyOccurrences` and not the refusal of the form. A refused form is not an event
itself.

## Accepted forms

The last column says what stands behind a spelling:

- A documented rule is a sentence of the Org Manual 9.8 that states the form.
- A documented example is a spelling that the manual shows.
- An interpretation is this reader's reading of a form that the manual shows.
- A choice is a rule of this profile that the manual does not state.

The page titles are those of the Org Manual 9.8.

| Form | Spelling | Support |
| --- | --- | --- |
| Line endings | LF, CRLF, CR, and none at the end of the source | choice |
| Byte order mark | U+FEFF at the start | choice |
| Blank | space, tab | choice |
| Heading | stars at the margin, then a space | documented rule, Headlines |
| Task word | a word of the caller, then a space or the line end | choice |
| Priority cookie | `[#A]`, or a number in the place of the letter | documented example, Priorities |
| Values of a cookie | one ASCII letter of either case, or a number from 0 to 64 | choice |
| Tags | last word, two colons around tag characters and colons | choice |
| Planning line | `DEADLINE:`, `SCHEDULED:`, `CLOSED:` | documented example, Deadlines and Scheduling, Export Settings |
| Place of a planning line | the line after a heading, in any letter case | choice |
| Directive | `#+`, a name of visible ASCII, a colon | choice |
| Comment | a hash, then a space or the line end | documented rule for a hash and whitespace, Comment Lines; choice for the space or the line end as the only ones |
| Property drawer | `:PROPERTIES:` | documented rule, Property Syntax |
| Place of a property drawer | after a heading or its planning line, or at the start of the document | choice |
| Property line | `:NAME: value` | documented example, Property Syntax |
| Name of a property | a word between colons, then a space or the line end | choice |
| Logbook drawer | `:LOGBOOK:` | documented example, Drawers |
| Other drawer | a name of `-` and `_` | choice |
| Drawer end | `:END:` | documented rule, Drawers |
| Drawer end in another letter case | `:end:`, `:End:` | choice |
| Block | `#+BEGIN_` to `#+END_` with one name | documented example, Comment Lines |
| Block name `COMMENT` | `#+BEGIN_COMMENT` | documented example, Comment Lines |
| Block name `src` | `#+begin_src` | choice |
| Letter case of a block | the keywords and the name match in any letter case | choice |
| Dynamic block | `#+BEGIN:` to `#+END:` | documented example, Dynamic Blocks |
| Dynamic block in another letter case | `#+begin:` to `#+end:` | choice |
| Table row | a bar as the first character that is not a blank | documented rule, Built-in Table Editor |
| Table rule | a bar and a dash at that place | documented rule for a line that starts with them, Built-in Table Editor; choice for a line with indentation |
| table.el table | border lines of plus signs and dash runs, closed by a border | choice |
| Bullet item | `-`, `+`, and `*` with indentation | documented rule, Plain Lists |
| Numbered item | digits, then a period or a right parenthesis | documented rule, Plain Lists |
| Numeric counter | `[@`, one or more ASCII digits, `]` | interpretation of the example `[@20]`, Plain Lists |
| Alphabetical counter `[@b]` | `[@b]` | documented example, Plain Lists |
| Alphabetical counter `[@a]` | `[@a]` | choice |
| Start counter | `[@start:3]` | choice |
| Checkbox | `[ ]`, `[-]`, `[X]` | documented rule, Checkboxes |
| Link | `[[PATH]]`, `[[PATH][DESCRIPTION]]` | documented rule, Link Format |
| Attachment link | `attachment:` at the start of a path, as in `[[attachment:info.org]]` | documented example, Attachment Links |
| Citation | `[cite:` | documented rule, Citations |
| Citation style | `[cite/nil:`, `[cite/noauthor/bare:` | documented example, Citations |
| Timestamp | `<2024-01-01>`, `[2024-01-01]`, with any digits | documented rule for the brackets, example for the date, Timestamps |
| Day word | optional | documented rule, Timestamps |
| Letters of a day word | ASCII letters, checked against no list | choice |
| Time | `09:00` | documented example, Timestamps |
| Time span | `09:00-10:00`, once | documented rule for the span, Timestamps; choice for one span at most |
| Repeater | `+1w`, with the units `h`, `d`, `w`, `m`, `y` | documented rule, Timestamps |

A tag character has the general category Letter, Mark, `Nd` or `Nl` in Unicode 16.0.0, or
is one of `_@#%`. The categories come from `thin-rust-regex`.

"One or more ASCII digits" is this reader's interpretation of the numeric counter.

Two timestamps with `--` between them are two events and one of text.

## Refused forms

| Spelling | Refusal |
| --- | --- |
| `++` or `.+` in a timestamp, a delay such as `-5d`, or a unit other than the five | `UndecidedSpelling` |
| A second span, a second repeater, or a time without two digits on both sides | `UndecidedSpelling` |
| Anything else after the date of a timestamp, and a blank before its closing bracket | `UndecidedSpelling` |
| A citation style other than the two above | `UndecidedSpelling` |
| `[x]` in the place of a checkbox | `UndecidedSpelling` |
| A list counter other than digits, `[@a]`, `[@b]` and `[@start:3]`, such as `[@A]`, `[@3x]`, `[@start:4]` or `[@]` | `UndecidedSpelling` |
| A drawer name with a character other than `-` and `_`, except `PROPERTIES` and `LOGBOOK` | `UndecidedDrawerName` |
| `:END:` in any letter case, outside a drawer and with a later end line | `UndecidedDrawerName` |
| A directive name with a character that is not visible ASCII | `UndecidedDirectiveName` |
| A block name other than `COMMENT` and `src` | `UndecidedBlockName` |
| A property name with a character that is not visible ASCII, in a property drawer | `UndecidedPropertyName` |

The four refusals of a name have the offset of its first byte.

The case of drawer names is ambiguous. The manual shows `PROPERTIES` and `LOGBOOK` in
uppercase on the pages Property Syntax and Drawers, and its rule that property keys have
no letter case does not cover the names of drawers. The reader accepts the uppercase names
and refuses `:properties:`.

The profile does not decide which characters can stand in the name of a drawer, or which
characters outside visible ASCII are whitespace in a name. A document with a drawer such
as `:NOTES:` is refused.

The opener of a drawer without an end line is text, so its name is not refused. The
refusal of a block name other than `COMMENT` and `src` is a choice, and so is its reach:
such an opener is refused with or without a last line.

## Choices of this reader

Lines:

- Every form except a heading can have indentation, and blanks can follow the last word
  of a line.
- The blanks at the start and the end of a line are space and tab. No other whitespace is
  skipped there.
- A hash and a tab start no comment, also where only blanks follow the tab. Such a line is
  text.
- An event of text ends at its line ending. The byte order mark is an event of its own.
- Links, citations and timestamps are not read in directives, comments and property
  values.

Headings:

- A heading line is always a heading, also between the first line of a block or a drawer
  and a later end line.
- The parent of a heading is the nearest open heading before it with fewer stars. A
  heading is open until one with the same number of stars or fewer follows.
- Any blanks can stand between the parts of a heading.
- `COMMENT` at the start of a title stays in the title.
- A priority cookie is read only directly after the task word, or after the stars where
  there is none. It needs no blank after it. A cookie later in the title is title text.
- A bracket that misses the rule of the cookie is title text, such as one with a number
  above 64 or with a leading zero.
- The word `::` alone is title text. A run of tags has a blank before it, so `[#A]:a:` has
  no tags.
- Only the first keyword of a planning line has an event.
- The position of a parent counts all events, also those of text.

Drawers and blocks:

- A drawer or a block needs its last line before the next heading. Without one its opener
  is text. This holds for `#+begin_src`, `#+begin_COMMENT` and `#+begin:`.
- Inside a drawer, the last line of a block stands before the end line of the drawer.
  Otherwise the opener of the block is text.
- The first end line after the opener ends a drawer, also inside a block. Another opener
  in the drawer has no end line of its own and is text.
- An end line of a drawer can open one, so it is refused outside a drawer where another
  end line follows before the next heading. Without that line it is text.
- The last line of a block without a first line is text. `#+end:` without one has the
  shape of a directive.
- `#+begin_` without a name is text.
- The body of a dynamic block is opaque, like that of any block.
- Only blanks can follow the name in the last line of a block, and the colon in `#+end:`.
- The name of a directive ends at the first colon.
- A tab after the colon of a property name makes the line no property line.
- A property name can contain a colon.
- A drawer whose lines are not all property lines is generic, whatever its names are.
- A comment between a heading, or its planning line, and `:PROPERTIES:` makes the drawer
  a generic one. Comments before a drawer at the start of the document do not.

Tables and lists:

- A line inside a table.el table is a border or starts with a bar. The table ends at the
  last border of these lines.
- A border has a dash run between each two plus signs, and one at each end.
- A blank or the line end follows the marker of a list item.
- A numeric counter keeps its bytes. Leading zeros and any number of digits are accepted,
  no integer is made from them, and `source_bytes` alone bounds their number.
- The counters `[@a]`, `[@b]` and `[@start:3]` match byte for byte. A counter and a
  checkbox need no blank after them.

Links, citations and timestamps:

- Each ends on the line where it starts. A bracket is unclosed where its closing mark does
  not occur later on its line, and then it is text.
- The first closing mark after the opener of a citation or a timestamp closes it, also
  where another bracket opens between them. A form in that range is not a form of its own:
  `[cite:@a [[b]]` is a citation up to its first `]`.
- A timestamp that is closed in this way and has an undecided spelling is refused, such as
  `<2024-01-01 <2024-01-02>`.
- The path of a link has no brackets, so `[[a [[b]]` has the link `[[b]]`. A description
  ends at the first `]]` and is not empty.
- The content of a citation can be empty.
- `[cite` and `attachment:` are lowercase. In another letter case, the first is text and
  the second is a path.
- The day word, the time and the repeater come in this order, each after one or more
  blanks.
- A time is digits and is not checked, like the date.

## Example

```rust
use thin_rust_org::{EventKind, Limits, parse};

let limits = Limits {
    source_bytes: 8 << 20,
    occurrences: 100_000,
    heading_level: 64,
    task_words: 256,
    task_word_bytes: 128,
};
let events = parse("* TODO Read\n", &["TODO", "DONE"], limits)?;
assert_eq!(events[1].kind, EventKind::TaskWord { index: 0 });
```
