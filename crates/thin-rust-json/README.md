<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-json

Read or write UTF-8 JSON documents and JSON Lines. Format encoded text, bytes, an
event slice or any value implementing `Json`. A string input represents
a complete document. Send `Event::String` for a string value.

```rust
use thin_rust_json::{Options, first_difference, format_into};

let mut text = String::new();
format_into(r#"{"x":1.00,"x":2}"#, Options::default(), &mut text)?;
assert_eq!(text, "{\n  \"x\": 1.00,\n  \"x\": 2\n}");
let difference = first_difference("[1,2]", "[1,3]", Options::default())?;
assert_eq!(difference.as_deref(), Some("/1"));
# Ok::<(), thin_rust_json::Error>(())
```

## Choose a reader

For a complete input, use `validate` on bytes or `validate_str` on text
when you only need validation. To inspect events in one pass, start with
`Reader::new` or `Reader::text`. Use `next_event_into` with a reusable
string for decoded escapes. Use `next_event` when an escaped event must
outlive the scratch buffer. `next_located` returns each event with the byte
range of its token, and a number keeps its spelling.
`next_raw_located` also keeps each [string body](#string-bodies) as written. `span` gives the source range of the last
event. `skip_value` validates and borrows a complete subtree, including its
original escape and number spellings. Call `finish` to validate the rest.

Use `read_batch` when several events must coexist. Pass a nonempty
slice initialized with `Event::Null` and process only the returned count.
A full batch needs another call or `finish`. Escaped events own their
text and can reuse storage when they replace another owned text event.

Use `select_fields` to borrow the first raw value for each requested
decoded name in the next object. Missing names give `None`. Unselected
content still has to be valid JSON.

```rust
use thin_rust_json::{Limits, Reader};

let mut reader = Reader::text(r#"{"v":1.00,"v":2,"other":[true]}"#, Limits::default())?;
let mut fields = [("v", None), ("id", None)];
reader.select_fields(&mut fields, &mut String::new())?;
reader.finish()?;
assert_eq!(fields, [("v", Some("1.00")), ("id", None)]);
# Ok::<(), thin_rust_json::Error>(())
```

For a single document larger than the input buffer, use `StreamReader`.
The host chooses the chunks and can pause after each event. Pass each
chunk by mutable reference until the reader returns `None`. At EOF,
`finish` checks for incomplete containers and can yield a final number.
A token can span many chunks, including splits inside a UTF-8 character,
escape or exponent. Its encoded size limit includes any quotes.

```rust
use thin_rust_json::{Event, Limits, StreamReader};

let limits = Limits { input: usize::MAX, ..Limits::default() };
let mut stream = StreamReader::new(limits, 64 * 1024);
let mut numbers = 0;
for mut chunk in b"[1.0e+2,3]".chunks(2) {
    while let Some(event) = stream.next_event(&mut chunk)? {
        numbers += usize::from(matches!(event, Event::Number(_)));
    }
}
numbers += usize::from(matches!(stream.finish()?, Some(Event::Number(_))));
assert_eq!(numbers, 2);
# Ok::<(), thin_rust_json::Error>(())
```

Use `visit_chunk` to consume a chunk in one call. The callback sees
each complete event. Handle the result of `finish` separately.

When a key or string can exceed memory, pass chunks to `FragmentReader`.
It delivers a start, decoded text at Unicode scalar boundaries and an end.
The encoded string limit includes both quotes. The other token limit
still bounds numbers, literals and punctuation. Drain between parts for
bounded ordered output. Sorting, redaction and duplicate detection require
whole keys via `Writer::key` and accept fragmented values.

```rust
use thin_rust_json::{FragmentReader, Limits, Options, Writer};

let mut reader = FragmentReader::new(Limits::default(), 64, 1 << 20);
let mut out = String::new();
let mut writer = Writer::compact(&mut out, Options::default());
for mut chunk in br#""a\uD83D\uDC08b""#.chunks(3) {
    while let Some(part) = reader.next_fragment(&mut chunk)? {
        writer.fragment(&part)?;
    }
}
if let Some(last) = reader.finish()? {
    writer.fragment(&last)?;
}
writer.finish()?;
assert_eq!(out, r#""a🐈b""#);
# Ok::<(), thin_rust_json::Error>(())
```

For JSON Lines, `JsonLines` lends a `Reader` per record. LF terminates a
record. A preceding CR is JSON whitespace and counts toward the record
limit. The final LF is optional. Empty input has no records. A blank line
fails JSON validation. Use `line()` for the one-based record number and
the error offset for the byte within it.

```rust
use thin_rust_json::{Formatter, JsonLines, Limits, Options};

let mut lines = JsonLines::new(Limits::default());
for mut chunk in b"true\r\n[1,2]".chunks(3) {
    while let Some(record) = lines.next_record(&mut chunk)? {
        record.finish()?;
    }
}
if let Some(record) = lines.finish()? {
    record.finish()?;
}
assert_eq!(lines.line(), 2);

let mut out = String::new();
Formatter::default().format_line("[ 1, 2 ]", Options::default(), &mut out)?;
assert_eq!(out, "[1,2]\n");
# Ok::<(), thin_rust_json::Error>(())
```

For a complete JSON Lines buffer, `JsonLines::visit_records` validates
the unread part of each record and reports byte offsets from a supplied
base. Use `JsonLines::partitions` to lend disjoint ranges to an existing
worker pool. With the optional `std` feature on native hosts,
`JsonLines::par_visit_records` runs up to the specified number of workers
including the calling thread. It returns the first record error in input
order. Callbacks can run out of order and continue after an error. Use
record offsets to restore order when collecting results.

```rust
use thin_rust_json::{JsonLines, Limits};

let mut ids = Vec::new();
JsonLines::visit_records(b"1\r\n2", 100, Limits::default(), |start, reader| {
    ids.push((start, reader.skip_value()?));
    Ok(())
})?;
assert_eq!(ids, [(100, "1"), (103, "2")]);
# Ok::<(), thin_rust_json::Error>(())
```

## String bodies

When the caller already has the characters between the quotation marks of
a string, use `unescape_into` to decode them. `escape_into` writes such a
body, byte for byte as `Writer` does. Both append to a buffer that the
caller owns and leave it unchanged after a refusal.

`escape_controls_into` writes the same kind of body with `\"`, `\\`, `\n`, `\r` and `\t`
as short escapes, and every other control scalar, including BACKSPACE, FORM FEED, DEL
and the C1 controls, as `\u00xx`. Use it where the output must carry no raw control.

```rust
use thin_rust_json::{escape_into, unescape_into};

let mut body = String::new();
escape_into("a\tb \"c\"", &mut body)?;
assert_eq!(body, r#"a\tb \"c\""#);
let mut text = String::new();
unescape_into(r"\ud83d\udc08", &mut text)?;
assert_eq!(text, "\u{1f408}");
assert_eq!(unescape_into(r"a\u12", &mut text).map_err(|e| e.offset), Err(5));
# Ok::<(), thin_rust_json::Error>(())
```

The refusal offset is a byte offset within the body. It equals the body
length when an escape is cut short.

A caller that charges storage to its own account uses
`unescape_into_with_memory` or `unescape_with_memory` with a
`thin_rust_allocation::Memory`. Each piece is admitted before the buffer grows.
`unescape_with_memory` returns a body without an escape borrowed and admits
nothing. A caller that writes into a
sink with its own error type uses `escape_pieces`, which returns the first
refusal of the sink unchanged.

`Reader::next_raw_located` reads a document and keeps each string body as
written, after checking the spelling of its escapes. A surrogate escape without
its pair passes this reader and stays undecoded until
`RawText::decode_with_memory` refuses it. That call decodes a body once, on the
caller's account, and reports offsets from the start of the document. The
input and depth limits apply to this reader. It decodes nothing, so
`Limits::work` is unused and the account alone bounds the decoded text.

```rust
use thin_rust_json::{Limits, RawEvent, Reader};

let mut reader = Reader::text(r#"["\ud800"]"#, Limits::default())?;
reader.next_raw_located()?;
let Some(RawEvent::String(body)) = reader.next_raw_located()?.map(|found| found.event) else {
    unreachable!("the document holds one string")
};
assert_eq!(body.as_written(), r"\ud800");
assert_eq!(body.plain(), None);
assert_eq!(body.start(), 2);
# Ok::<(), thin_rust_json::Error>(())
```

## Representations

The reader implements the grammar in RFC 8259. It rejects a leading byte
order mark, unpaired UTF-16 surrogates, trailing data and non-JSON number
forms. `next_raw_located` alone passes an unpaired surrogate, undecoded.
Read through `Ok(None)` to validate the whole document. Discard a
reader or writer after any error. A writer requires `finish` to check for
unfinished containers. `format_into` restores the destination on error.

By default, ordered and sorted output use LF, two spaces per level, one space after a
colon and no trailing newline. Empty containers stay on one line. Strings
escape quotes, backslashes and ASCII control characters using the short
escapes where available and lowercase hexadecimal otherwise. Array order
and number spellings survive unchanged. Ordered output retains duplicate
keys. Sorted output orders each object by decoded UTF-8 key bytes and
refuses duplicates. Set `Options::redact` to decoded property names to
replace their values at every depth with `"[redacted]"`. Validation
continues inside hidden values.

Reuse a `Formatter` across documents. Choose `compact()` to omit layout
whitespace or `unique_keys()` to check duplicates without sorting the
output. Combine the two when needed. `format_line` writes one compact
record and charges its final LF to the output limit. `write_with` accepts
generated events and restores the destination on failure.

To stream output, use `Writer::new` or `Writer::compact`. Send events
and call `drain` at chunk boundaries, including after the last event.
It preserves the original destination prefix and the cumulative output
budget. Sorted mode holds an open object until it can reorder the members.
A formatter transaction holds the whole document. Failed sink calls leave
the entire chunk pending. Account for partial writes before retrying.
Earlier output can escape before a later syntax error. Use a temporary
destination if publication must be atomic.

Exact mode accepts a single encoded document, validates it and preserves
every byte. It refuses layout changes, uniqueness checks, redaction and
individual events. The comparison function returns an RFC 6901 pointer. Repeated keys share a pointer. A
difference limited to wire spelling points to the root.

## Resources and errors

By default the library uses `core`, `alloc`, `thin-rust-allocation`,
`thin-rust-byte-search`, `thin-rust-error` and `thin-rust-hex`.
Set `Limits` for each encoded input, the output, nesting depth and working storage.
Generated events have no input document size. The output and depth limits
still apply. See [storage costs](OPTIMIZATIONS.md) for the working limits.

Each error reports its cause and zero-based byte offset. The structured
error code starts with `json-` and ends with `syntax`, `utf8`, `duplicate`,
`exact`, `input`, `token`, `fragment`, `output`, `allocation`, `worker`, `depth` or `work`
according to the corresponding `Kind`. Its only field is `offset`, a byte count.
The accounted string operations add the code `json-storage`, whose fields are
`offset`, where the refused piece of the body starts, and `cause`, the refusal
of the account.

## Guidance for callers

Use the [reader selection guide](OPTIMIZATION.md) to choose a storage
strategy. The [chunked JSON skill](skills/thin-rust-json-streaming/SKILL.md)
covers a split exponent and includes a [fragment example](skills/thin-rust-json-streaming/references/fragments.md).
The [JSON Lines skill](skills/thin-rust-json-lines/SKILL.md) covers raw
field selection, record offsets and worker limits.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
