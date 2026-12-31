<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-markdown

Syntax events for Markdown, each with the bytes of the source that it covers. The
crate needs `alloc` and no standard library, forbids unsafe code and builds for
`wasm32-unknown-unknown`.

## Syntax

`parse` reads CommonMark 0.31.2 with the five extensions of GitHub Flavored Markdown
0.29: tables, task list items, strikethrough, extended autolinks and the tag filter.
The extensions are always on. Where the two specifications differ outside the
extensions, CommonMark 0.31.2 counts.

## Events

`Document::events` gives the start and the end of each block and inline, and the text
between them, in document order. Each event comes with a byte range of the source.

- The range of a node holds the ranges of everything inside it, so a slice of the
  source quotes the node exactly. The content of a code or HTML block includes its last
  line ending. A block that ends with a code or HTML block inside a container
  includes the line ending of its last line; any other block ends before the
  line ending that follows its content.
- Escapes and character references are resolved in `Event::Text` outside code blocks,
  in link destinations and titles, and in the info string of a code block. Autolinks
  resolve character references only, and `\|` in a table cell is a pipe in them too. Code spans, code blocks and raw HTML are literal,
  so an escape or a character reference in them stays as it is written. The one
  exception is `\|` in a table cell, which is a pipe in a code span too, as GFM requires.
- In every text a line ending is one line feed, or a space in a code span. U+0000 is
  U+FFFD, and the prefixes of the containers are gone. The text borrows from the source
  where the two are equal.
- One stretch of text can come in several events.
- `Event::Definition` reports a link reference definition where it stands. A writer
  of HTML passes over it.
- An item of a task list has an `Event::TaskMarker` at the start of its first
  paragraph.
- Every row of a table has as many cells as the header row.

The crate writes neither HTML nor Markdown. A writer of HTML that applies the tag
filter asks `filtered_tags` which `<` of an `Event::Html` to replace.

## Read many documents

`parse_in` reads a document as `parse` does and takes its working storage from a
`Scratch` of the caller. The `Document` has its own storage and borrows from its source,
so it stays valid while the same `Scratch` serves the next one. A `Scratch` can be used
again after a refusal, and no definition of one document is visible to the next.

`Scratch::capacity_bytes` gives the bytes that it holds between two documents, and
`release_capacity` gives them back.

## Limits

Every text is a Markdown document, so `MarkdownError` only reports a limit that the
caller set. `Limits` has no defaults.

- `length` is the number of bytes in the source.
- `depth` is the number of nodes that are open at once, blocks and inlines together. A
  list and its item are two.
- `definitions` is the number of link reference definitions.
- `nodes` is the number of nodes. A table fills up its short rows, so columns times
  rows can exceed the length of the source.

The call depth of the reader does not follow the nesting of the input.

## Outside data

- The caller passes a function that gives the text of a named character reference. The
  crate ships no names. CommonMark takes them from the list of HTML5.
- Link labels match under the full case fold of Unicode 16.0.0, from the rows with
  status C or F of the
  [`CaseFolding.txt`](https://www.unicode.org/Public/16.0.0/ucd/CaseFolding.txt) of that
  release. The SHA-256 digest of the file is
  `6f1f9c588eb4a5c718d9e8f93b782685e5c7fec872cf05e8e6878053599e09bb`.
  The general categories come from `thin-rust-regex`, in the same release.

A copy of the crate keeps the notice of the Unicode License with the fold table.

## Choices that the specifications leave open

- Parentheses in a link destination without angle brackets nest up to 32 deep.
- The last line of a paragraph can be the header row of a table, and the lines before
  it stay a paragraph. A line that begins another block is not a delimiter row, so
  `- | -` is a list item.
- The delimiters of strikethrough follow the flanking rules of `*`, and the two runs
  have the same length.
- Emphasis takes precedence over strikethrough where the two cross: in `~~*a~~*` the
  asterisks form emphasis and both pairs of tildes stay text. Spans that nest or stand
  side by side all form.
- A link that is written with brackets takes the place of an extended autolink in its
  text. An extended autolink inside an open bracket ends before the `]` of that
  bracket.
- The domain of an extended autolink comes after `www.` and has a period of its own.
- Character references are resolved in autolinks of both kinds.

## Example

```sh
cargo run --example thin-rust-markdown-portable
```
