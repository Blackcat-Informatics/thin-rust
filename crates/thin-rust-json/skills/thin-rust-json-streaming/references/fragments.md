<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Drain a JSON string while decoding it

Use `FragmentReader` with separate limits for the document, non-string
tokens and encoded strings including their quotes. It carries at most
12 bytes of an unfinished scalar or escape pair. It leaves `work`
unused. Keep `Writer` in ordered mode for bounded output. Sorting can
retain an entire object. Sorting, redaction and uniqueness checks all
require complete keys.

```rust
use thin_rust_json::{Error, FragmentReader, Limits, Options, Writer};

#[test]
fn drain_split_string() -> Result<(), Error> {
    let limits = Limits { work: 0, ..Limits::default() };
    let mut input = FragmentReader::new(limits, 16, 128);
    let mut buffer = String::new();
    let mut output = Writer::compact(&mut buffer, Options { limits, ..Options::default() });
    let mut received = String::new();
    for mut chunk in br#""a\ud83d\udc08b""#.chunks(2) {
        while let Some(part) = input.next_fragment(&mut chunk)? {
            output.fragment(&part)?;
            output.drain(|text| {
                received.push_str(text);
                Ok(())
            })?;
        }
    }
    assert_eq!(input.finish()?, None);
    output.finish()?;
    assert_eq!(received, r#""a🐈b""#);
    Ok(())
}
```

Use a real sink in place of the test collector. `drain` keeps the whole
pending chunk if the sink fails. Account for any partial write before
retrying. This test expects a string at the root. For an arbitrary
document, also forward any fragment from `finish` and drain it before
finishing the writer.
