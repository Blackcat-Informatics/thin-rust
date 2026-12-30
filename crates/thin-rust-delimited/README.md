<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-delimited

Read and write UTF-8 CSV and TSV in caller storage. Preserve field spelling
and record endings, or split plain lines without interpreting any quotes.
The library needs only `core`, `thin-rust-byte-search` and `thin-rust-error`.
It allocates nothing,
uses safe Rust and has no Cargo features.

```toml
[dependencies]
thin-rust-delimited = "0.1.1"
```

## Replay a record

```rust
use thin_rust_delimited::{Dialect, Error, Limits, Quote, Reader, Width, Writer};

fn replay() -> Result<(), Error> {
    let input = b"a,\"b\"\"c\"\r\n";
    let mut reader = Reader::new(input, Dialect::CSV, Limits::UNBOUNDED, Width::First)?;
    let mut writer = Writer::new(Dialect::CSV)?;
    let mut out = [0; 10];
    let mut scratch = [0; 3];
    let mut used = 0;
    while let Some(field) = reader.next_field()? {
        let quote = if field.quoted() { Quote::Always } else { Quote::Bare };
        let value = field.decode(&mut scratch)?;
        used += writer.write(value, quote, field.end(), &mut out[used..])?;
    }
    assert_eq!(&out[..used], input);
    Ok(())
}

assert_eq!(replay(), Ok(()));
```

## Read chunks

Feed any split of the input to `StreamReader`, including a split inside
a UTF-8 character, a doubled quote, a leading mark or CRLF. The callback
borrows complete fields from the chunk. The reader saves an unfinished
field in the supplied buffer, including a field waiting for its ending.
Allow as many bytes as the longest raw field, including quotes. Keep a
separate buffer to decode doubled quotes.

```rust
use thin_rust_delimited::{Dialect, Error, Limits, StreamReader, Width};

let mut space = [0; 12];
let mut rows = StreamReader::new(Dialect::CSV, Limits::UNBOUNDED, Width::First, &mut space)?;
let mut fields = 0;
for chunk in b"a,\"b\"\"c\"\r\n1,2".chunks(2) {
    rows.feed(chunk, |_| fields += 1)?;
}
let summary = rows.finish(|_| fields += 1)?;
assert_eq!((fields, summary.records, summary.width), (4, 2, Some(2)));
# Ok::<(), Error>(())
```

`finish` emits any final field, including an empty field after a last
delimiter. Wait for its result before committing the fields. `feed_with`
and `finish_with` accept a cancellation check. Byte offsets count from
the start of the stream, including any stripped mark.

## Read fields in pieces

A field can be longer than the storage a caller wants to give it. Use
`FragmentReader` to receive each field in pieces. It needs no buffer, since
it keeps at most four bytes of input between calls. The visitor can fail,
and its error comes back unchanged in `VisitError::Visitor`.

```rust
use thin_rust_delimited::{Dialect, FragmentReader, Limits, VisitError, Width};

#[derive(Debug, PartialEq)]
struct Full;

let mut reader = FragmentReader::new(Dialect::CSV, Limits::UNBOUNDED, Width::First)?;
let (mut raw, mut text, mut fields) = (String::new(), String::new(), 0);
let mut visit = |part: thin_rust_delimited::Fragment<'_>| {
    if raw.len() + part.raw().len() > 64 {
        return Err(Full);
    }
    raw.push_str(part.raw());
    text.push_str(part.text());
    fields += usize::from(part.end().is_some());
    Ok(())
};
for chunk in b"\"a\"\"b\",c\n".chunks(3) {
    reader.feed(chunk, &mut visit)?;
}
let summary = reader.finish(&mut visit)?;
assert_eq!((raw.as_str(), text.as_str()), ("\"a\"\"b\"c", "a\"bc"));
assert_eq!((fields, summary.records), (2, 1));
# Ok::<(), VisitError<Full>>(())
```

Join `raw` to recover the spelling or `text` to recover the value. A fragment
borrows until the visitor returns. `is_first` marks the start of a field and
`end` is present in its last fragment, which can be empty. `range` counts from
the start of the stream. A null arrives as one fragment with `is_null`, so
it stays distinct from empty text.

A fragment ends at a chunk boundary, after a doubled quote, at the end of the
field or after bytes held from the previous chunk, so its size depends on the
chunks. The joined fields, the first
refusal and its offset match those of `Reader`. A field can still fail after
some of its fragments arrive. Commit nothing until `finish` succeeds.
Delivery ends at the first failure, including one from the visitor.

## Choose a grammar

The starting point is [RFC 4180 section 2](https://www.rfc-editor.org/rfc/rfc4180#section-2).
Use UTF-8 and choose distinct ASCII bytes for the delimiter, quote and
optional null marker. CR and LF are reserved. A quote inside quoted text
is doubled. The reader preserves spaces and embedded line endings.
It assigns no header, numeric type or date interpretation.

- `Dialect::CSV` uses a comma and a double quote. It accepts LF and CRLF,
  rejects a lone CR outside quotes and refuses an initial byte order mark.
  `Dialect::TSV` changes the delimiter to a tab.
- `Dialect::PERMISSIVE` consumes one leading mark and admits CR as well.
  Original offsets include the consumed bytes. To preserve the mark as
  content use `Mark::Keep`. A mark inside quotes always belongs to the value.
  With two leading marks, stripping the first leaves a value that begins
  with the second. Minimal quoting protects it on output. Use `Mark::Keep`
  for byte-exact replay.
- Set `Endings::CrLf` or `Endings::Lf` to require that spelling for every
  terminator. All dialects report `End::Eof` for a last record without a
  terminator. A caller can refuse that record.
- Empty input has no records. An empty line has one empty field. A final
  delimiter adds an empty field. With `Null::Empty` that field is absent.
  With `Null::Marker(b'~')` the bare field `~` is absent. Quoted text always
  carries a value. The default `Null::Never` retains all fields as text.

Use `lines(text, separator)` to split at any ASCII separator. Ranges include
the separator. With LF separation, the ending distinguishes CRLF from LF
and both bytes stay in the line. A mark stays in the text. Use `line_form`
before joining lines to reject empty strings and internal separators.
Only a last line may lack its separator.

## Choose a spelling for output

For the CSV and TSV record writers of PurRDF use `Mark::Keep` and
`Quote::Minimal`. Choose `Quote::Always` for the sole empty string of
a one-field record, so that the record stays distinct from a blank line.
Use LF for the record ending except where the table specifies CRLF.

| Record writer | Delimiter | Ending | Other fields |
| --- | --- | --- | --- |
| `RFC4180`, `LPG_CSV` | Comma | LF | Minimal |
| `SSSOM_TSV` | Tab | LF | Minimal |
| `SPARQL_RESULTS` | Comma | CRLF | Minimal |
| `CSVW_CELLS` | Comma | LF | Always quoted |

These choices reproduce the field and record bytes. Header selection,
skipped rows and cell interpretation belong to the application.

## Bounds and failure

`Limits` caps record count, fields per record, record bytes and field bytes.
Bytes count the original spelling with quotes. Record size includes the
delimiters and excludes the final line ending. Zero is a real limit.
`Width::First` checks every record against the first. `Width::Fixed(n)`
checks all records against `n`. Use `Width::Any` for unequal widths.

Read until `next_field` returns `Ok(None)`. The completed `summary` gives
the record count and common width. The width is absent for empty input
and for records of unequal widths. A failed read stays failed. Discard
provisional fields on failure. `Error` reports the kind and zero-based byte
offset. Use `next_with` and `write_with` to poll a stop request.

`Field::range` covers the spelling without its separator. Use `raw` to
inspect the original or `decode` with `scratch_len()` bytes to obtain the
value. Only a doubled quote needs scratch. `Quote::Bare` refuses any
value that would change meaning. `Quote::Minimal` quotes it if possible.
An empty null alone at end of input needs a record terminator. Use
`Writer::prepare` to charge the exact byte count before reserving storage.
A short buffer leaves the destination and writer unchanged and reports
the required length in `Kind::Space`.

Use `Prepared::try_emit` to send the pieces to a fallible sink. It
returns the first sink error and advances the writer only if the sink
accepts the entire spelling and ending. Discard or roll back a partial
write before retrying.

See the [performance guide](OPTIMIZATIONS.md) for the cost of replay.

## Structured errors

`Error::visit` reports one code followed by `offset` as a `ByteCount`.
Reads count from byte zero of the original input. A request error has
offset zero. For a short destination, the offset is its length and a
second `ByteCount` named `needed` gives the required capacity. Only
`delimited-space` has this second field. For a split field, the offset
is the first input byte beyond the joining buffer and `needed` gives
the raw field length seen so far.

| Code | Meaning |
| --- | --- |
| `delimited-dialect` | A control is invalid or conflicts with another. |
| `delimited-mark` | The dialect rejects a leading byte order mark. |
| `delimited-utf8` | A field contains invalid UTF-8. |
| `delimited-quote` | A quote is misplaced or unclosed, or text follows a closing quote. |
| `delimited-ending` | The dialect excludes the record ending. |
| `delimited-width` | A record has the wrong number of fields. |
| `delimited-records` | The stream exceeds the record count limit. |
| `delimited-fields` | A record exceeds the field count limit. |
| `delimited-record-bytes` | A record exceeds its byte limit. |
| `delimited-input-bytes` | A chunk would take the input length beyond `usize::MAX`. |
| `delimited-field-bytes` | A field exceeds its byte limit or its encoded length overflows. |
| `delimited-spelling` | The requested spelling cannot represent the value unambiguously. |
| `delimited-space` | The destination is too short for the field. |
| `delimited-finished` | A field follows the end of the stream. |
| `delimited-cancelled` | The caller requested cancellation. |

The reader checks count limits, scans the spelling within the byte
limits, checks the ending, then checks UTF-8 and width. A grammar
failure can therefore precede an earlier invalid byte in the same field.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples in its documents. The three complete license texts accompany the crate.
