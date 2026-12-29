---
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: CC-BY-4.0
name: thin-rust-json-lines
description: Read JSON Lines (JSONL), select fields without a value tree, or divide complete records among a bounded number of Rust workers.
---

# Process JSON Lines

Use `thin-rust-json` with no features for serial input or a caller-owned
pool. For arbitrary chunks, exhaust `JsonLines::next_record` and validate
each returned `Reader` with `finish`. At EOF also check the reader from
`JsonLines::finish` for an unterminated final record.

For a complete buffer, `visit_records` checks each unread suffix and
adds the record start to errors. Pass the buffer's starting byte offset
as the base. Reuse one scratch string across records. `select_fields`
returns the first match for each decoded name and borrows the original
value spelling. Missing fields give `None`.

```rust
use thin_rust_json::{Error, JsonLines, Limits};

#[test]
fn record_offsets() -> Result<(), Error> {
    let data = b"{\"v\":1.00}\r\n{}";
    let mut scratch = String::new();
    let mut found = Vec::new();
    JsonLines::visit_records(data, 100, Limits::default(), |start, record| {
        let mut fields = [("v", None)];
        record.select_fields(&mut fields, &mut scratch)?;
        found.push((start, fields[0].1));
        Ok(())
    })?;
    assert_eq!(found, [(100, Some("1.00")), (112, None)]);
    Ok(())
}
```

The input limit applies per record, including CR and excluding LF.
Blank lines fail validation. For parallel work retain any trailing
partial line until the next buffer or EOF. Give complete lines to
`JsonLines::partitions` and process each range with `visit_records`.
For native scoped workers enable `std` and use `par_visit_records`.
Its nonzero worker limit includes the calling thread. Callbacks may
run out of order and continue after an error. Collect by byte offset
when order matters.

Put the test in `tests/json_lines.rs` and run
`cargo test --locked --test json_lines`. Verify malformed unread fields
and blank lines before accepting a record stream.
