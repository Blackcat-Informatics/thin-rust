<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-yaml

Write YAML 1.2 from events. You send one event after another, and the writer appends the
text to your string. It keeps no document tree, and you set every limit.

The crate writes and does not read. It needs `alloc`, has no dependency outside
thin-rust, and contains no unsafe code. The same events give the same bytes on a native
host and on `wasm32-unknown-unknown`.

## Write a document

```rust
use thin_rust_yaml::{Event, Layout, Limits, Properties, Style, Workspace, Writer};

let none = Properties::default();
let text = |value| Event::Scalar { properties: none, value, style: Style::Text };
let typed = |value| Event::Scalar { properties: none, value, style: Style::Plain };

let mut out = String::new();
let mut workspace = Workspace::default();
let limits = Limits { output: 4096, depth: 8, retained: 1024 };
let mut writer = Writer::new(&mut out, limits, &mut workspace);
for event in [
    Event::DocumentStart { explicit: false },
    Event::MappingStart { properties: none, layout: Layout::Block },
    text("name"),
    text("depot"),
    text("open"),
    typed("true"),
    text("reply"),
    text("true"),
    text("stops"),
    Event::SequenceStart { properties: none, layout: Layout::Flow },
    typed("7"),
    text("7"),
    Event::SequenceEnd,
    Event::MappingEnd,
    Event::DocumentEnd { explicit: false },
] {
    writer.event(&event)?;
}
writer.finish()?;
assert_eq!(out, "name: depot\nopen: true\nreply: 'true'\nstops: [7, '7']\n");
# Ok::<(), thin_rust_yaml::Error>(())
```

Send your strings with `Style::Text`. Send numbers, Booleans and null with
`Style::Plain`, as `7`, `true` and `null`. The writer puts quotes around a text that a
reader would take for another type, so `"true"` comes back as a string and `true` as a
Boolean.

To write a JSON value, send each object as a mapping and each array as a sequence, in
the order of the source. Send keys and strings as `Style::Text`, and the source text of
each number, Boolean and null as `Style::Plain`.

## Styles

`Style::Text` takes the first of these that fits:

1. Plain, if the grammar admits the text at its place, no reader gives it another type,
   and it has no tab, no line break and no `---` or `...` at its start. The types cover
   the core schema of YAML 1.2, and the Boolean, number, date, merge and null forms of
   YAML 1.1, such as `yes`, `0b1`, `2026-01-02` and `<<`. They also cover the forms that
   readers in use take beyond the specifications, such as `e18`, `0X1F` and `2026-1-2`.
   Text with two dots, such as `1.2.3`, stays plain: the float page of YAML 1.1 admits
   it as a number, and the readers that were tried take it as text.
2. Literal, after `|`, for text with line breaks and no tab in a block collection or at
   the root. No line may end in white space. At the root the first line with content may
   not begin with a space.
3. Single quotes, if every character is printable and there is no line break and no tab.
4. Double quotes, on one line, with escapes.

Every other style is written as you name it. If it cannot spell the value at its place,
the writer refuses the event with `Kind::Style`. That applies to a block scalar in a
flow collection, to a plain scalar with `: ` inside, and to a character that only an
escape can spell. It applies to an empty plain item of a flow sequence without an anchor
or a tag, and to plain text that begins with the marker `---` or `...` at the root or as
a key in a block mapping. A block scalar at the root is also refused if its first line
with content begins with a space. `Style::DoubleQuoted` spells every value.

A value has LF as its line break. Any other break, such as CR, is a character of the
text and gets an escape.

## Layout

- Each step of indentation is two spaces. A sequence stands at the column of its key. A
  collection in a sequence begins on the line of its `-`, and a block collection with an
  anchor or a tag on the line after it.
- An empty collection is `[]` or `{}`. A flow collection has the form `[a, b]` or
  `{k: v}`.
- `Layout::Auto` is flow inside a flow collection and block everywhere else.
  `Layout::Block` inside a flow collection is refused with `Kind::Layout`.
- A key is written as `key:`. These keys begin with `?`: a collection, an empty node
  without an anchor or a tag, a key of more than one line and a key of more than 1,024
  characters. In a block mapping, so does a scalar key whose value has a line break or
  more than 128 bytes.
- A literal or folded scalar that begins with a space or a line break has the
  indentation indicator `2`. At the root only one without any other character has it.
- The first document has no `---` unless you ask for it or its root is an empty node.
  Each later one has it.
- The text ends with a line break. The writer never breaks a line of your text, and it
  writes no comment and no directive.

## Limits and errors

`Limits` has no default. `output` bounds the bytes of the stream, `depth` the open
collections, and `retained` the anchors of one document: 16 bytes for each distinct name
and the name itself. A count equal to its limit is accepted.

An `Error` has a `Kind` and the count of bytes written before the refused event. The
first refusal restores your string to the length that it had before the writer, and each
later call gives the same error. Dropping a writer before `finish` restores the string
too.

Call `Writer::drain` between events to send the pending text and use its space again.
Drained bytes cannot be recalled after a refusal.

An alias needs an earlier anchor of its name in the same document, or the writer refuses
it with `Kind::Alias`.

See [OPTIMIZATIONS](OPTIMIZATIONS.md) for costs and measurements.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples in its
documents. The three complete license texts accompany the crate.
