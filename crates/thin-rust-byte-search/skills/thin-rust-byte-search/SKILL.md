---
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: CC-BY-4.0
name: thin-rust-byte-search
description: Find the first delimiter, control byte or member of a byte class in a borrowed Rust slice without allocating. Use for byte offsets in framing and tokenizer loops.
---

# Find a boundary in a byte slice

Use `thin-rust-byte-search` with no features. Pass the slice first.
Choose `find_byte` for one needle or `find_byte2` for either of two.
For a string scanner that must also reject raw ASCII controls, use
`find_byte2_or_below` with 32 as the exclusive bound. For an irregular
set, build one `[bool; 256]` and borrow it with `find_byte_in`.

Keep the base offset when advancing through a buffer. Test the scanner
on the bytes after an opening quote. In this example the space is legal
and the raw tab stops the scan before the quote.

```rust
use thin_rust_byte_search::find_byte2_or_below;

#[test]
fn first_string_boundary() {
    let wire = b"\"a b\t\"";
    let start = 1;
    let hit = find_byte2_or_below(&wire[start..], b'"', b'\\', 32);
    assert_eq!(hit.map(|offset| start + offset), Some(4));
    assert_eq!(find_byte2_or_below(b"a b", b'"', b'\\', 32), None);
}
```

A hit identifies one byte. Inspect it before advancing. A backslash
introduces an escape and a quote can close the string. Carry a pending
escape across buffers. `None` means the slice ended without a hit.
The scanner does no decoding or UTF-8 validation. For JSON grammar and
split escapes use a JSON reader.

Put the test in the consumer's `tests/byte_boundary.rs` and run
`cargo test --locked --test byte_boundary`. When replacing an existing
scan, compare results on an empty slice, a hit at offset zero, an absent
needle and a hit just beyond the first 32 bytes.
