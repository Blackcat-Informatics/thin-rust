---
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: CC-BY-4.0
name: thin-rust-json-streaming
description: Parse one large JSON document in arbitrary byte chunks, handle a split number at EOF or stream oversized JSON strings with bounded memory.
---

# Stream one JSON document

Use `thin-rust-json` with no features. Choose `Reader` if the full
document is in memory. Otherwise choose `StreamReader` when each token
fits a known limit. Set `Limits::input` for the entire document, `depth`
for nesting and `work` for each decoded escape buffer. The second
constructor argument limits each encoded token, including string quotes.

Use `visit_chunk` to consume a whole buffer. To pause after an event,
call `next_event` repeatedly with a mutable slice until it returns
`None`. Process borrowed events before reusing the buffer. Always call
`finish` at EOF. A number can end at the last byte of the document.

```rust
use thin_rust_json::{Error, Event, Limits, StreamReader};

#[test]
fn split_exponent() -> Result<(), Error> {
    let mut reader = StreamReader::new(Limits::default(), 16);
    let mut count = 0;
    for chunk in b"-1.20e+3".chunks(3) {
        reader.visit_chunk(chunk, |_| {
            count += 1;
            Ok(())
        })?;
    }
    assert_eq!(count, 0);
    assert_eq!(reader.finish()?, Some(Event::Number("-1.20e+3")));
    Ok(())
}
```

Discard the reader on a visitor, syntax, encoding or limit error.
Earlier callbacks can already have produced output. Stage output until
success when incomplete results must stay private.

For keys or values larger than memory, use `FragmentReader` and drain
`Writer` between parts. The reference `references/fragments.md` shows
how to carry a split surrogate pair through compact output.

Put the test in `tests/json_chunks.rs` and run
`cargo test --locked --test json_chunks`. Also try a truncated exponent
and check that `finish` rejects it.
