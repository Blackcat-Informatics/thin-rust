<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-byte-search

Find the first byte that matches one byte, either of two bytes, or a
caller-supplied byte class. The search returns a zero-based offset into the
supplied slice, or `None` when there is no match. The crate uses `core` alone.

```rust
use thin_rust_byte_search::{find_byte, find_byte2};

let input = b"record\r\nrest";
assert_eq!(find_byte(input, b'\n'), Some(7));
assert_eq!(find_byte2(input, b'\n', b'\r'), Some(6));
```

Use `find_byte_in` with a borrowed `[bool; 256]` for a byte class. Set the entry
at each member's numeric value to true. Set the other entries to false.
The search treats the input as raw bytes.

Use `find_byte2_or_below(input, first, second, below)` to stop on either
delimiter or a byte strictly below the threshold. For a JSON string,
use a quote, a backslash and 32 to include ASCII control characters.

See the [search selection guide](OPTIMIZATION.md) and the
[byte boundary example](skills/thin-rust-byte-search/SKILL.md).

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0`. The three license texts accompany the crate.
