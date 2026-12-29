---
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: CC-BY-4.0
name: thin-rust-regex
description: Compile Unicode regular expressions for linear-time search, named captures and replacement, or bound a request's search work and replacement bytes with thin-rust-regex.
---

# Search text with thin-rust-regex

Use `thin-rust-regex` where the pattern can come from a caller and the
search time must stay linear in the text. Compile each pattern once and
share the `Regex` value; it is reference counted and cheap to clone.

## Choose the dialect first

The syntax is the Unicode dialect of the README. Lookaround and backreferences
have no linear-time search, so the compiler refuses them: `(?=a)` gives
`unknown or duplicate mode` and `\1` gives `unrecognized escape`, each with a
byte offset. Do not retry those patterns with another engine unless the caller
requires their semantics. A pattern that could split a UTF-8 character is also
refused in byte mode (`(?-u)`), so use the Unicode mode for text.

Offsets from `find`, `captures` and the `try_` methods count bytes. Slice the
text only at the offsets the crate returns.

## Bound a request

Create one `MatchLimits` for the request and pass it to every bounded call. The
budget counts steps across calls and limits the states live at once. The first
call past either bound returns `MatchLimit`; the work already charged stays
charged. A search that finds nothing is a success with no match, not a refusal.

Replacement takes a second bound: the number of bytes appended to the caller's
string. On refusal `try_replace_all_into` returns `ReplaceError::Output` and
leaves the destination's original contents. Use `replace_all` only for text
whose size and pattern you already trust.

```rust
use thin_rust_regex::{Error, MatchLimits, Regex, ReplaceError};

let pattern = Regex::new(r"(?<item>[a-z]+)-(?<id>\d+)")?;
let mut limits = MatchLimits::default();
assert_eq!(pattern.try_is_match("item-42", &mut limits), Ok(true));

let mut out = String::from("prefix/");
let refused = pattern.try_replace_all_into("a-1 b-2", "$id", &mut out, 2, &mut limits);
assert!(matches!(refused, Err(ReplaceError::Output { limit: 2, .. })));
assert_eq!(out, "prefix/");
# Ok::<(), Error>(())
```

`tests/skill.rs` runs this example and the refusals above. Run
`cargo test -p thin-rust-regex --test skill` after changing the dialect or the budget code.

## Failure modes

- Compilation returns `Error::Syntax { offset, reason }` or `Error::CompiledTooBig`.
  Report the offset and the reason for a syntax error. `CompiledTooBig` has no offset;
  report its byte limit, because no single place in the pattern is at fault.
- A set may be empty, as `[^\s\S]`. It is valid and matches nothing, so it gives a miss,
  not an error. An unknown `\p{...}` name is a syntax error.
- `MatchLimit` means the request ran out of budget, not that the pattern failed.
  Raise the limit only for a caller who owns the request.
- A walk over all matches (`find_iter`, `try_find_iter`) is one search per match.
  With a pattern such as `[^z]*z|a` on a long run of `a`, the walk can take
  time quadratic in the text. Put `MatchLimits` on the walk, not on each match.

## Check

Run the focused test before a change to the dialect, the bounds or the replacement path:

```sh
cargo test -p thin-rust-regex --test skill
```
