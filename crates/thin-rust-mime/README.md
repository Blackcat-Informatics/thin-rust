<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-mime

The structure of a MIME message as borrowed events, after RFC 2045, RFC 2046 and
RFC 5322. The reader allocates nothing and forbids unsafe code. The caller sets
every limit.

## Events

`Reader` walks one complete message and yields the start of each entity, its
header fields, the empty line, its body and its end. For a multipart it also
yields the preamble, each delimiter line and the epilogue.

Each byte of the message belongs to exactly one event, in order. Joining
`Event::raw` writes the message back with its folds, line endings and padding.

## Structure

- The CRLF before a delimiter line belongs to the delimiter, so a body ends with a
  line break only when the message has one more. Where a delimiter line directly
  follows a field or another delimiter line, that line keeps its CRLF.
- A line that begins with two hyphens and an open boundary is a delimiter line,
  whatever follows on it. Where several open boundaries match, the longest one
  counts.
- A delimiter of an outer multipart ends every entity inside it. `Event::End`
  says whether a multipart had its closing delimiter.
- A `message/rfc822` body is read as a message, and so is a part of a
  `multipart/digest` without a Content-Type. Other `message` types are one body.
- An entity whose Content-Type has invalid syntax is one body, because RFC 2045
  section 5.2 recommends reading it as plain text. A byte above 127 makes the
  field invalid, also in a quoted string or a comment, and so does a NUL without
  a backslash. `ContentType::parse` gives the caller the refusal of that field.
- An entity with an unrecognized Content-Transfer-Encoding is one opaque body,
  whatever its Content-Type says, as RFC 2045 section 6.4 requires.
- Only CRLF ends a line. A CR or LF alone is content.

## Refusals

`MimeError` gives an offset in the message for a malformed or unfinished field, a
second Content-Type or Content-Transfer-Encoding in one entity, a multipart
without exactly one valid boundary of its own, and base64 or quoted-printable on
an entity with parts, which RFC 2045 section 6.4 forbids. `ValueError` gives an offset in the field body.
The reader yields nothing after a refusal.

## Limits

- `Limits::message` is the length of the message.
- `Limits::header_line` is the length of one line in a header section. RFC 5322
  forbids a sender more than 998 characters and advises a receiver to accept
  longer lines, so the crate adds no ceiling. Lines of a body have no limit.
- `Limits::fields` is the number of header fields in one entity.
- The length of the `Open` slice is the nesting depth. Each multipart and each
  enclosed message that is open takes one element.

## The caller's part

- Decode a body by its Content-Transfer-Encoding with `thin-rust-mime-transfer`
  or `thin-rust-quoted-printable`, and read encoded words in a header.
- Apply the rules of each header field. The reader interprets Content-Type and
  Content-Transfer-Encoding only, and keeps bytes outside US-ASCII as they are.
- Decide what to keep of a message that is refused or cut short.

## Example

```sh
cargo run --example thin-rust-mime-portable
```
