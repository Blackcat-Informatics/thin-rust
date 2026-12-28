<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# A bounded record pipeline

Run `make examples` to execute these sections together on a native host
and in WebAssembly. The caller uses the [workspace versions](capabilities.md)
of the crates. Each code block continues the same program.

## Read a gzip member into CSV fields

Bound compressed input before decoding. Cap decoded bytes independently.
Keep field storage separate from the decoder window. A malformed field
ends the entire import, since the parser may already have consumed a
prefix of the refused slice. Keep the count and digests private until
both the trailer and the last record have passed.

```rust
use thin_rust_deflate::{GzipDecoder, Level, MemberStatus, gzip};
use thin_rust_delimited::{Dialect, Field, Limits, StreamReader, Width};
use thin_rust_frame::frame_le_with;
use thin_rust_sha2::Sha256;

let csv = b"one,1\r\ntwo,2\r\n";
let file = gzip::compress(csv, Level::DEFAULT);
assert!(file.len() <= 128);
let mut decoder = GzipDecoder::new();
decoder.set_limit(64);
let mut scratch = [0; 12];
let limits = Limits { records: 2, fields: 2, field_bytes: 12, record_bytes: 25 };
let mut rows = StreamReader::new(Dialect::CSV, limits, Width::Fixed(2), &mut scratch)?;
let mut sha = Sha256::new();
let mut tree = thin_rust_blake3::RecordHasher::new();
let mut visit = |field: Field<'_>| {
    frame_le_with(field.raw().as_bytes(), &mut |part| {
        sha.update(part);
        tree.update(part);
    });
};
for mut input in file.chunks(3) {
    loop {
        let step = decoder.try_feed_member_with(input, |part| rows.feed(part, &mut visit))?;
        input = &input[step.consumed..];
        match step.status {
            MemberStatus::NeedsInput => break,
            MemberStatus::End if input.is_empty() => break,
            MemberStatus::Header(_) | MemberStatus::End => continue,
            MemberStatus::OutputFull => unreachable!("64 bytes fit in a call"),
        }
    }
}
decoder.finish()?;
assert_eq!(decoder.members(), 1);
assert_eq!(rows.finish(visit)?.records, 2);
```

## Check the framed identity

The format above identifies raw field spellings in pairs. A record
ending contributes no bytes. Every field contributes its eight-byte
little-endian length and its original spelling. Compare both streamed
digests with a fixed preimage and use the hex encoder in caller storage.

```rust
let bytes = b"\x03\0\0\0\0\0\0\0one\x01\0\0\0\0\0\0\0\x31\
              \x03\0\0\0\0\0\0\0two\x01\0\0\0\0\0\0\0\x32";
let digest = sha.finalize();
assert_eq!(digest, Sha256::digest(bytes));
assert_eq!(tree.finalize(), thin_rust_blake3::hash(bytes));
let mut digits = [0; 64];
let text = thin_rust_hex::encode_to_slice(&digest, &mut digits)?;
assert_eq!(thin_rust_hex::decode_32_canonical(text), Some(digest));
```

## Index the result

Charge the slot array to a memory ceiling. The key and digest live in
the slot. Refuse an excessive reservation, use the existing table and
release its storage through the original account.

```rust
use thin_rust_allocation::{Ceiling, Memory, OrderedTable};
let mut ceiling = Ceiling(1024);
let mut memory = Memory::new(&mut ceiling);
let mut index = OrderedTable::from_sorted([(1_u32, digest)], &mut memory)?;
assert!(index.reserve(1024, &mut memory).is_err());
assert_eq!(index.get(&1), Some(&digest));
index.release(&mut memory)?;
assert_eq!(memory.admitted_bytes(), 0);
```

## Bound a label rewrite

Count only the appended bytes against the output limit. Work spent on a
refused attempt remains charged. Retry with room for the entire label.

```rust
use thin_rust_regex::{MatchLimits, Regex, ReplaceError};
let pattern = Regex::new("([a-z]+),([0-9]+)")?;
let mut budget = MatchLimits { steps: 4096, states: 64 };
let mut label = String::from("row ");
let rewrite = |out: &mut String, max, work: &mut MatchLimits| {
    pattern.try_replace_all_into("one,1", "$2=$1", out, max, work)
};
assert!(matches!(rewrite(&mut label, 4, &mut budget), Err(ReplaceError::Output { .. })));
assert_eq!(label, "row ");
rewrite(&mut label, 5, &mut budget)?;
assert_eq!(label, "row 1=one");
```

## Keep the cause of a truncated diagnostic

The display has a byte limit. The command parser retains the original
token position and the typed reason. Reuse its workspace for the next
request after inspecting the error.

```rust
use thin_rust_args::{Arg, Kind, Meta, Outcome, Spec, UsageKind};
let meta = Meta { name: "import", version: "1", about: "Read records." };
let spec = Spec {
    args: vec![Arg::new("file", Kind::Value, "PATH", "Input file.").long("file")],
    groups: vec![],
    subcommands: None,
};
let prepared = spec.prepare()?;
let mut parser = prepared.workspace();
let Err(Outcome::Usage(error)) = parser.parse(&["--file".into()], &meta) else {
    unreachable!("file requires a value")
};
let mut buffer = [0; 8];
let diagnostic = thin_rust_error::render_into(&*error, &mut buffer)?;
assert!(diagnostic.truncated);
assert_eq!(diagnostic.error.index, Some(0));
assert!(matches!(diagnostic.error.kind, UsageKind::MissingValue { .. }));
assert!(parser.parse(&["--file=data.csv.gz".into()], &meta).is_ok());
```
