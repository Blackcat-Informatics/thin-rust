<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-toml

Read a [TOML 1.1](https://toml.io/en/v1.1.0) document as events that borrow from
it, and write events as a TOML document in one fixed layout. The reader finds
every fault that TOML defines, also a key that is defined twice. It builds no
document tree and decodes no number or date. The caller gets their source text and
converts it as needed.

The crate uses `core` and `alloc`, has no unsafe code and builds for
`wasm32-unknown-unknown`. Its dependencies are `thin-rust-byte-search`,
`thin-rust-error`, `thin-rust-hex` and `thin-rust-time`.

```toml
[dependencies]
thin-rust-toml = "0.1.0"
```

## Example

```rust
use thin_rust_toml::{Event, Kind, ReadLimits, Reader, WriteLimits, Writer};

let read = ReadLimits {
    input_bytes: 4096,
    scalar_bytes: 256,
    depth: 8,
    events: 1000,
    retained_bytes: 4096,
};
let write = WriteLimits { depth: 8, events: 1000, retained_bytes: 4096, output_bytes: 4096 };

let input = "[ server ]\nhosts=[\"a\\u002Eexample\",'b']";
let mut strings = Vec::new();
let mut out = String::new();
let mut reader = Reader::new(input.as_bytes(), read);
let mut writer = Writer::new(&mut out, write);
while let Some(located) = reader.next_event()? {
    writer.event(located.event)?;
    if let (Event::Scalar { .. }, Some(text)) = (located.event, located.text) {
        strings.push((text, located.start..located.end));
    }
}
writer.finish()?;
assert_eq!(strings[0], ("a.example".into(), 18..34));
assert_eq!(out, "[server]\nhosts = [\"a\\u002Eexample\", 'b']\n");

let mut reader = Reader::new(b"a = 1\na = 2", read);
let error = loop {
    match reader.next_event() {
        Ok(Some(_)) => {}
        Ok(None) => unreachable!("the key is defined twice"),
        Err(error) => break error,
    }
};
assert_eq!((error.kind, error.offset), (Kind::Conflict, 6));
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Events

`Reader::next_event` returns one `Located` event for each call, in source order,
and `None` at the end. The byte range is half-open. `Located::text` is the decoded
name of a key segment or the decoded text of a string. It borrows from the input
unless the source has an escape.

| Event | Byte range |
| --- | --- |
| `Comment` | From `#` to before the newline or the end of the input |
| `TableHeader`, `ArrayTableHeader` | The whole header with its brackets |
| `HeaderEnd` | Empty, at the end of the header |
| `KeyValue` | The key, from its first segment to its last |
| `KeySegment` | One segment, with its quotes |
| `ArrayStart`, `ArrayEnd` | The bracket |
| `InlineTableStart`, `InlineTableEnd` | The brace |
| `Scalar` | The value, with the delimiters of a string |

- A header is one of the two header events, one or more segments and `HeaderEnd`.
- A pair is `KeyValue`, one or more segments and one value.
- A value is a `Scalar`, or an array of values or an inline table of pairs between
  its two events.
- A comment stands between statements, or between the parts of an array or an
  inline table. Compare its range with that of its neighbor to see whether they
  share a line.

The kind of a scalar is one of the four string forms, an integer, a float, a
boolean, an offset date-time, a local date-time, a local date or a local time. The
base of an integer shows in its source text. An integer always fits an `i64`.

## Order of the checks

The reader works in steps. A step is a whole header, a key with its equals sign, a
scalar, a comment, or one bracket or brace. A failing step returns none of its
events, and the caller has the events of all steps before it. A caller that needs a
whole document drops them when an error comes.

The input length is checked before anything else. Within a step the order is:

1. `Syntax` and the limit `scalar_bytes`, whichever has the lower offset, and
   `Syntax` if both have the same one
2. `Range`
3. `Conflict`
4. The limits `depth`, `events` and `retained_bytes`

A comment, or a scalar that is not a string, fails in its own step if no document
can have the character after it. What follows a string, a bracket or a header is for
the next step.

## Errors

A `ReadError` has a kind, a byte offset and a place, which is a line and a column
counted from 1. A column counts characters, not bytes. Each later call returns the
same error.

| Kind | Meaning | Offset |
| --- | --- | --- |
| `Syntax` | The input breaks the grammar or a spelling rule. | The first character that no document can have after the characters before it, or the input length if the input ends too early |
| `Range` | An integer does not fit 64 bits. | The start of the integer |
| `Conflict` | A name is already defined in a way that does not admit this use. | The start of that key segment |
| `Limit` | A count is over a limit. | See the table of limits |

So `a = 2021-02-30` fails at offset 12, because no date in that month has 3 as the
first digit of its day.

A `WriteError` has a kind and the index of the refused event. `Incomplete` is a kind
of the writer alone: `finish` came inside a statement.

Both errors implement `StructuredError`. The code is `toml-read-` or `toml-write-`
with the kind in lower case. The fields of a read error are `offset`, `line`,
`column`, `limit` and `attempted`. Those of a write error are `index`, `limit` and
`attempted`. A field without a value is absent.

An allocation that fails is not one of these errors. It ends the program as in the
standard collections, so set the limits to what the host can hold.

## Read or write many documents

`Reader::new_in` and `Writer::new_in` take the storage for names, open containers and
key segments as a `ReadScratch` or a `WriteScratch`. `Reader::into_scratch` and
`Writer::finish_into` give it back, also after an error, for the next document. No
name of one document is defined in the next, and each limit counts from zero.

`capacity_bytes` gives the bytes that the storage holds between two documents, and
`release_capacity` gives them back. The events borrow from the input and decoded
text is a string of its own, so neither is part of this storage.

## Limits

The caller sets every field of `ReadLimits` and `WriteLimits`. The crate presets no
limit. A count equal to its limit is accepted.

| Limit | Counts | Attempted value | Offset for a reader |
| --- | --- | --- | --- |
| `input_bytes` | Bytes of the input | The input length | The limit, without a place |
| `scalar_bytes` | Source bytes of one scalar or one key segment, with delimiters | The limit plus 1 | The start of the item plus the limit |
| `depth` | Arrays and inline tables open together | The limit plus 1 | The opening bracket or brace |
| `events` | Events of the document | The limit plus 1 | The start of the first event over the limit |
| `retained_bytes` | For each name that is defined, its decoded bytes plus 16 | The total with the first name over the limit | The start of that segment |
| `output_bytes` | Bytes that the writer appends | The total with the refused event | None |

A reader has no `output_bytes`, and a writer has no `input_bytes` or `scalar_bytes`.
Headers and dotted keys do not count for `depth`. The total of `retained_bytes` only
grows: `a.b = 1` and `a.c = 2` count 51 for the names `a`, `b` and `c`.

## Write

`Writer::event` appends to a `String` of the caller. It takes the same `Event` values
as the reader gives, and a caller can make its own. The writer checks the order of the
events, each source text, the integer range and the rules on names. It decodes a name
itself, so an event has no second copy that could differ. A conflict and the limit
`retained_bytes` come at the event that completes the key.

A refused event writes nothing. After it the output is an incomplete document, and
every later call returns the same error. Call `finish` at the end.

The events alone decide the layout:

- Each header, each pair and each comment between statements ends with a line feed. A
  header takes one line. A pair does too, unless a string in it has newlines or a comment
  stands in its value.
- One space stands on each side of `=`, and none beside a dot or inside the brackets of a
  header.
- A comma and a space stand before each item of an array and each pair of an inline table
  except the first. No comma follows the last one, unless a comment does.
- An inline table with a pair has a space after `{` and one before `}`. An empty one is
  `{}`.
- A comment in an array or an inline table ends its line. The comma of the item before it
  comes first, if there is such an item, then a space. What follows the comment starts the
  next line without a comma or a space, also another comment or the closing `]` or `}`.

| Read from | Written |
| --- | --- |
| `a=[1,2,]` | `a = [1, 2]` |
| `a={b=1,c.d=2}` | `a = { b = 1, c.d = 2 }` |
| `a={}` | `a = {}` |
| `[ a . "b" ]` | `[a."b"]` |

Source texts keep their bytes. Reading the output gives the same events and texts
again, with other ranges. Blank lines and spacing are not events and are not kept.

`push_string` spells plain text as a basic string, and `push_key` spells it as a bare
key where that is possible. Both append to a buffer of the caller.

## Choices

TOML leaves some points open or states them in more than one place. This crate
decides them so:

- A byte order mark and any byte sequence that is not UTF-8 are refused.
- Newlines in a string of several lines stay as the input has them.
- An escape for a surrogate or for a value above `U+10FFFF` is a `Syntax` error.
- The letters `T` and `Z` of a date-time can be in lower case.
- A day must exist in its month and year. Second 60 is accepted at any time, because
  the days with a leap second are not known in advance.
- A dotted key does not enter a table that a header created, even if that header only
  passed it. After `[a.b.c]` and `[a]`, the key `b.d` is a `Conflict`. The header
  `[a.b]` is still valid.
- `[[a.b]]` is accepted if a dotted key created the table `a`.

## Comparison with the specification

The documents in the tests of this crate were written for it. The specification has
example blocks of its own, but its file states no license, so neither the repository nor
the package holds its text. The comparison with those blocks is run by hand, outside the
repository:

1. Get the Markdown file of the specification, edition TOML v1.1.0, and keep it outside the
   repository. The recorded result is for the file with this SHA-256 digest, from a local
   copy stored on 2026-12-29:
   `fb0690ba38f66d592f5d15655d8fa52be0f530315a289995571c5fa506fa4215`.
2. Take each fenced block whose opening fence is marked `toml`: the lines between the two
   fences, with their line feeds. There are 57. Read each one as a document of its own,
   under limits that none of them reaches.
3. Record for each block whether it is accepted and the number of its events. For a
   refused block also record the kind and the offset of the error.
4. Write the events of each accepted block, read the output and write it again. The
   events and decoded texts must be equal, and so must the two outputs.

The result is 55 blocks accepted and 2 refused. The specification marks a line as
invalid in both of the refused ones:

| Block | Events before the error | Error |
| --- | ---: | --- |
| Under Key/Value Pair, a key without a value | 2 | `Syntax` at 6 |
| Under Keys, a first line without a key | 0 | `Syntax` at 0 |

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples in its
documents. The three complete license texts accompany the crate.
