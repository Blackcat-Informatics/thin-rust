<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-json

Read or write one UTF-8 JSON document. Format encoded text, bytes, an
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

## Representations

The reader implements the grammar in RFC 8259. It rejects a leading byte
order mark, unpaired UTF-16 surrogates, trailing data and non-JSON number
forms. Read through `Ok(None)` to validate the whole document. Discard a
reader or writer after any error. A writer requires `finish` to check for
unfinished containers. `format_into` restores the destination on error.

Ordered and sorted output use LF, two spaces per level, one space after a
colon and no trailing newline. Empty containers stay on one line. Strings
escape quotes, backslashes and ASCII control characters using the short
escapes where available and lowercase hexadecimal otherwise. Array order
and number spellings survive unchanged. Ordered output retains duplicate
keys. Sorted output orders each object by decoded UTF-8 key bytes and
refuses duplicates. Set `Options::redact` to decoded property names to
replace their values at every depth with `"[redacted]"`. Validation
continues inside hidden values.

Exact mode accepts a single encoded document, validates it and preserves
every byte. It refuses redaction and individual events. The comparison
function returns an RFC 6901 pointer. Repeated keys share a pointer. A
difference limited to wire spelling points to the root.

## Resources and errors

The library uses `core`, `alloc` and `thin-rust-error`. Set `Limits` for
each encoded input, the output, nesting depth and working storage.
Generated events have no input document size. The output and depth limits
still apply. See [storage costs](OPTIMIZATIONS.md) for the working limits.

Each error reports its cause and zero-based byte offset. The structured
error code starts with `json-` and ends with `syntax`, `utf8`, `duplicate`,
`exact`, `input`, `output`, `depth` or `work` according to the corresponding
`Kind`. Its only field is `offset`, a byte count.
