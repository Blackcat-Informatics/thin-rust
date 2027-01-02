<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-yaml`

## Resources

The writer appends to a `String` of the caller, up to `output` bytes. It borrows each
event and keeps none. A `Workspace` holds one byte for each open collection and the
anchor names of the current document. The first 16 levels need no heap storage. `depth`
bounds the levels and `retained` the anchors.

## Automatic

- A plain scalar goes from your text to the output in one copy. Quoted text is copied in
  the runs between its escapes, and a literal line by line.
- One pass over a text gathers all that the choice of style needs. A text of 32 bytes or
  more is searched with `thin-rust-byte-search`, a shorter one in a loop.
- The search for the first character with an escape uses the same two forms.
- Anchor names are in an ordered table, so a lookup takes a count of comparisons that
  grows with the logarithm of the count of names.
- No operation recurses, so depth does not use the call stack.

## Opt-in

- Name a style when you know it. `Style::Plain` for a number skips the tests for other
  types. `Style::DoubleQuoted` spells any text.
- Ask for `Layout::Flow` at the root for a smaller text if the collections are deep: a
  block collection takes two spaces for each level on each line. A flat document can be
  longer in flow, as the small record below is.
- Call `Writer::drain` between events to send a long stream through a small string.

## Maximum throughput

- Reserve room in the output string before `Writer::new`. Without it the string grows by
  doubling.
- Keep one `Workspace` and one string for many documents. Such a document allocates
  nothing once both have their size.

Measured with `make bench CRATE=thin-rust-yaml` on an AMD Ryzen AI Max+ 395 with rustc
1.103.0-nightly (47a8f579a, 2026-12-20), the default x86-64 target and one thread. Each
time is the median of 25 samples, with the low and high estimates in brackets. The load
average of the host was about 50, so the ranges are wide and no small difference counts.
Each row checks its text before the clock starts. The fresh form makes a new string and a
new workspace for each call, and the kept form uses both again.

| Document | Output | Fresh | Kept |
| --- | ---: | --- | --- |
| Small record, block | 95 B | 857 ns [726, 1,156]; 1 alloc, 4 resize | 936 ns [598, 1,037]; 0 alloc |
| Small record, flow | 101 B | 809 ns [684, 854]; 1 alloc, 4 resize | 757 ns [688, 836]; 0 alloc |
| 4,096 short strings, block | 48 KB | 209 µs [188, 228]; 1 alloc, 13 resize | 233 µs [196, 250]; 0 alloc |
| 4,096 short strings, flow | 48 KB | 173 µs [160, 193]; 1 alloc, 13 resize | 173 µs [155, 185]; 0 alloc |
| One plain field of 64 KiB | 66 KB | 30.6 µs [28.5, 31.5]; 1 alloc, 1 resize | 29.3 µs [28.1, 29.9]; 0 alloc |
| One field of Greek, 64 KiB | 66 KB | 28.9 µs [28.7, 29.5]; 1 alloc, 1 resize | 27.9 µs [27.3, 28.3]; 0 alloc |
| One field of prose in single quotes, 64 KiB | 67 KB | 67.3 µs [64.9, 72.0]; 1 alloc, 13 resize | 70.0 µs [64.5, 73.8]; 0 alloc |
| One literal of 64 KiB | 70 KB | 74.4 µs [70.5, 104]; 1 alloc, 13 resize | 101 µs [69.2, 119]; 0 alloc |
| One field with an escape in every 7 bytes, 64 KiB | 75 KB | 259 µs [249, 274]; 1 alloc, 14 resize | 273 µs [250, 293]; 0 alloc |
| 128 levels | 258 B | 4.46 µs [4.22, 5.37]; 2 alloc, 7 resize | 4.11 µs [4.02, 4.28]; 0 alloc |

The same documents on `wasm32-unknown-unknown` under Node.js 27.0.0-alpha.0.6.0, with a
kept workspace and string, called from a module that the repository does not hold. Each
time is the median of 25 samples with the quartiles in brackets, without the start of the
host:

| Document | Time |
| --- | --- |
| Small record, block | 1.89 µs [1.61, 2.01] |
| Small record, flow | 1.56 µs [1.32, 1.73] |
| 4,096 short strings, block | 445 µs [410, 488] |
| 4,096 short strings, flow | 397 µs [344, 461] |
| One plain field of 64 KiB | 47.6 µs [39.8, 58.2] |
| One field of Greek, 64 KiB | 43.4 µs [39.0, 50.0] |
| One field of prose in single quotes, 64 KiB | 120 µs [119, 151] |
| One literal of 64 KiB | 157 µs [127, 175] |
| One field with an escape in every 7 bytes, 64 KiB | 523 µs [399, 572] |
| 128 levels | 9.14 µs [8.66, 9.73] |

No comparison with another implementation is recorded.

## Minimum memory

- Set `retained` to zero for a stream without anchors. The writer then refuses the first
  one.
- Set `depth` to the deepest nesting of your format. A level takes one byte, and the
  levels beyond the first 16 come in steps of 16.
- `Workspace::retained_bytes` counts the capacity that it keeps, and `Workspace::release`
  gives it back.
- With `Writer::drain` after each event, the string holds the text of one event.

## Trade-offs

Other forms were measured too. Each variant was built as a program of its own, and the
programs took turns for three rounds. The figures are medians of the three medians, with
a kept workspace.

| Search for the characters that decide the style | 4,096 short strings, flow | Plain, 64 KiB | Prose, 64 KiB | Escapes, 64 KiB |
| --- | ---: | ---: | ---: | ---: |
| A loop over a table of 256 entries | 164 µs | 94.6 µs | 129 µs | 282 µs |
| `find_byte_in` for every length | 214 µs | 28.0 µs | 75.9 µs | 288 µs |
| `find_byte_in` from 32 bytes on, and the loop below (used) | 158 µs | 32.2 µs | 73.2 µs | 282 µs |
| A test of 32-byte blocks without branches, and the loop for the rest | 179 µs | 13.7 µs | 74.1 µs | 285 µs |

- The block test is twice as fast on a long text without any special character. It took
  longer for the short strings, and about the same time for prose and escapes. It is not
  used, because it needs a second statement of each set of
  characters beside the table.
- The same test with a branch for each character was slower than the loop: 265 µs for
  prose and 919 µs for escapes, where the loop took 111 µs and 283 µs in the same rounds.
- The levels in a vector of bytes took as long as the packed levels: 640 ns and 636 ns for
  the small record in flow. The packed form is used, because a fresh workspace then needs
  one allocation less.
- A text that begins as a number is read once more, to tell a number or a date from text
  such as `555-1234`. So is one that begins with `.`, `e` or `E`, or with a sign and `_`. Any
  other text is decided by its first byte or by a short list of words.
- A collection as a key always begins with `?`, also where the grammar admits a short
  form, because its end is unknown when its start is written.
- Indentation can make the size of a block document grow with the square of its depth, if
  each level has a line of its own. Bound it with `output` and `depth`.
