<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-regex

Regular expressions over UTF-8 text with Unicode 16.0 properties. The time of one
search grows linearly with the text for every pattern. A walk over all matches is one
search for each match, and the section on [bounds](#bounds) shows how to limit it.
A match is the leftmost one. At the same start an earlier
alternative wins, and each repetition prefers more or fewer rounds as it is
written.

The crate depends on `thin-rust-error` and `thin-rust-hex`. It needs `alloc` and no
standard library, contains no unsafe code and builds for
`wasm32-unknown-unknown`. The default feature `std` adds no item. It turns on the
feature of the same name in the two dependencies.

```toml
[dependencies]
thin-rust-regex = "0.1"
```

## Use

```rust
use thin_rust_regex::Regex;

let pattern = Regex::new(r"(?<item>[a-z]+)-(?<id>\d+)")?;
let captures = pattern.captures("item-42").unwrap();
assert_eq!(captures.name("id").unwrap().as_str(), "42");
assert_eq!(pattern.replace_all("item-42", "$id/$item"), "42/item");
assert_eq!(pattern.replace_literal("item-42", "$1"), "$1");
# Ok::<(), thin_rust_regex::Error>(())
```

- `is_match`, `find` and `captures` search the whole text. `find_at` and
  `captures_at` start later in it and keep the context of the conditions.
- `find_iter`, `captures_iter`, `split` and `splitn` walk over the matches.
- `replace`, `replace_all` and `replacen` expand `$1`, `$name` and `${name}`.
  `replace_literal` writes its text as it is, and `replace_with` calls the caller.
- `captures_read` writes the offsets into `CaptureLocations` that the caller keeps.
- `escape` and `escape_into` quote a text, so that outside verbose mode it matches
  exactly itself.
- `RegexBuilder` sets the first modes and the size limit of the program.
- `Parser::parse` gives the resolved syntax tree of the module `tree`, and
  `RegexBuilder::build_with` derives data from it beside the program.
- `unicode` holds the general categories, the blocks and the case variants.

All offsets count bytes. A group that is repeated zero times keeps its number and
its name and never takes part in a match.

## Syntax

A character stands for itself, except `\ . + * ? ( ) | [ { ^ $`. The closing
`]` and `}` stand for themselves outside a set or a count.

| Form | Meaning |
| --- | --- |
| `.` | Any character but a line feed. With `s` any character, with `R` any but a line feed or carriage return |
| `xy` | `x`, then `y` |
| `x\|y` | `x`, or else `y`. Either may be empty |
| `x*`, `x+`, `x?` | Zero or more, one or more, zero or one, with more preferred |
| `x{n}`, `x{n,}`, `x{n,m}` | Exactly `n`, at least `n`, `n` to `m`. A count has at most 32 bits |
| `x*?`, `x+?`, `x??`, `x{n}?`, `x{n,}?`, `x{n,m}?` | The same counts, with fewer preferred |
| `(x)` | A numbered group |
| `(?<name>x)`, `(?P<name>x)` | A numbered group with a name. The name starts with a letter or `_` and goes on with letters, numbers, `_`, `.`, `[` and `]`. Letters are the characters of the property `Alphabetic` |
| `(?:x)` | A group without a number |
| `(?flags)` | Set modes up to the end of the group around it |
| `(?flags:x)` | A group without a number and with its own modes |

A second repetition needs a group around the first, as in `(?:a{2})*`.

### Modes

Letters before a `-` turn a mode on and letters after it turn one off, as in
`(?is-m:x)`. A mode occurs once in a list.

| Mode | Effect |
| --- | --- |
| `i` | Compare by simple case folding |
| `m` | `^` and `$` also hold at the start and the end of a line |
| `s` | `.` matches every character |
| `R` | A line ends with CR, LF or CRLF, for `.` and with `m` for `^` and `$` |
| `U` | Exchange which repetitions prefer more and which prefer fewer |
| `x` | Verbose: ignore white space, and `#` up to the line end, in a set too |
| `u` | Unicode definitions, on at the start. Without it, `\d`, `\w`, `\s`, the word conditions and case folding follow ASCII |

### Conditions

| Form | Holds |
| --- | --- |
| `^`, `$` | At the start and the end of the text, or of a line with `m` |
| `\A`, `\z` | At the start and the end of the text |
| `\b`, `\B` | At a word boundary, and anywhere else |
| `\<`, `\b{start}` | At the start of a word |
| `\>`, `\b{end}` | At the end of a word |
| `\b{start-half}` | Where no word character stands before |
| `\b{end-half}` | Where no word character stands after |

A word character is one of `Alphabetic`, `M`, `Nd`, `Pc` or `Join_Control`, and
without `u` one of `[0-9A-Za-z_]`.

### Escapes

| Form | Character or set |
| --- | --- |
| `\a`, `\f`, `\t`, `\n`, `\r`, `\v` | U+0007, U+000C, U+0009, U+000A, U+000D and U+000B |
| `\xHH`, `\uHHHH`, `\UHHHHHHHH` | The character of two, four or eight hexadecimal digits |
| `\x{H}`, `\u{H}`, `\U{H}` | The character of one or more hexadecimal digits |
| `\` and ASCII punctuation or white space | That character |
| `\d`, `\w`, `\s` | A decimal digit (`Nd`), a word character, white space (`White_Space`) |
| `\D`, `\W`, `\S` | Any other character |
| `\pX`, `\p{name}` | A character with a property |
| `\PX`, `\P{name}` | A character without it |

A property is a general category or a group of them (`L`, `Lu`, `LC`), a script, a
binary property, or one of `Any`, `ASCII` and `Assigned`. With `=` or `:` it takes a
value: `gc`, `sc`, `scx`, `age`, `gcb`, `wb` or `sb` and their long names, as in
`\p{Script_Extensions=Greek}` and `\p{Age:6.0}`. An age holds the characters of
earlier releases too. Case, spaces, `_`, `-` and a leading `is` do not count in a
name. The names are those of the Unicode data, long and short, with these exceptions,
which are refused:

- `Composition_Exclusion`, `Full_Composition_Exclusion`,
  `Changes_When_NFKC_Casefolded`, the four properties `Expands_On_NFC`,
  `Expands_On_NFD`, `Expands_On_NFKC` and `Expands_On_NFKD`, `kEH_NoMirror` and
  `kEH_NoRotate`.
- The age `Unassigned`.
- The values of `gcb` and `wb` that hold no character: `E_Base`, `E_Base_GAZ`,
  `E_Modifier` and `Glue_After_Zwj`.

The surrogates are no characters, so `\p{Cs}` matches nothing.

### Sets

| Form | Meaning |
| --- | --- |
| `[abc]`, `[a-z]` | One of the listed characters, or of a range |
| `[^abc]` | Any other character |
| `[a[bc]]` | A set within a set adds its members |
| `[[:alpha:]]`, `[[:^alpha:]]` | An ASCII class and its complement |
| `[x&&y]` | In both |
| `[x--y]` | In `x` and not in `y` |
| `[x~~y]` | In exactly one of them |

- The ASCII classes are `alnum`, `alpha`, `ascii`, `blank`, `cntrl`, `digit`,
  `graph`, `lower`, `print`, `punct`, `space`, `upper`, `word` and `xdigit`.
- An operator takes everything on its left as one operand. `^` negates the result.
- `]` stands for itself as the first member, also after `^` or an operator.
- `-` stands for itself as the first or last member, after a range or a set and before
  `[`, as in `[a-c-e]`, `[\d-z]` and `[a-[x]]`.
- An operator needs a member on its left. In the first position, also after `^` or
  another operator, its two characters stand for themselves, as in `[&&a]`, unless the
  same character follows a third time: then the first stands for itself and the other
  two act on the set, as in `[&&&a]`, which matches nothing, and `[---a]`, which
  matches `-` alone.
- Every escape for a character or a set works in a set. A condition does not.
- With `i`, a set is folded before its complement is taken, as in `[^a]` and `\P{Lu}`.
- A set may be empty, as `[^\s\S]`, and then matches nothing.

### What is not in the syntax

Lookaround and backreferences have no linear-time search and are refused. A
pattern whose match could split a character is refused as well: without `u`, `.`,
`\D`, `\W`, `\S`, `\x` above `7F` and a set beyond ASCII. The dialects of XSD and
`XPath`, with forms such as `\i`, `\c` and `\p{IsBasicLatin}` for a block, stay with the consumer
that needs the dialect. It translates them with `unicode::lookup` and the other
tables.

## Refusals

A malformed pattern gives `Error::Syntax` with the byte `offset` and a `reason`. A
pattern that is too large gives `Error::CompiledTooBig` with the limit and no offset,
because no single place is at fault.

| Reason | Example | Offset |
| --- | --- | --- |
| `group is missing its closing parenthesis` | `(a` | The innermost open `(` |
| `unexpected closing parenthesis` | `a)` | The `)` |
| `group nesting exceeds 250` | | The `(` too many |
| `unclosed mode group` | `(?i` | The `(` |
| `empty mode specification` | `(?)`, `(?i-)` | The `(` |
| `unknown or duplicate mode` | `(?ii)`, `(?=a)` | The letter |
| `invalid capture name` | `(?<1>a)` | The `(` |
| `duplicate capture name` | `(?<a>b)(?<a>c)` | The second `(` |
| `missing closing delimiter` | `(?<a`, `\p{L`, `[[:alpha]` | After the opening delimiter |
| `repetition has no operand` | `*a` | The repetition |
| `nested quantifier requires a group` | `a*+` | The second repetition |
| `expected a 32-bit repetition count` | `a{,2}` | Where the number belongs |
| `invalid repetition range` | `a{3,2}`, `a{2` | The `{` |
| `trailing backslash` | `a\` | The `\` |
| `unrecognized escape` | `\1` | The `\` |
| `invalid word boundary` | `\b{starts}` | The `\` |
| `missing Unicode category` | `\p` | After the `p` |
| `unknown Unicode property` | `\p{None}` | The `\` |
| `incomplete hexadecimal escape` | `\x4` | The `\` |
| `invalid scalar escape` | `\u{d800}`, `\x4g` | The `\` |
| `bracketed set is missing its closing bracket` | `[a` | The innermost open `[` |
| `character class nesting exceeds 250` | | The `[` too many |
| `missing class member` | `[a-` | The end |
| `reversed character range` | `[c-a]` | The first character of the range |
| `class range needs a scalar endpoint` | `[a-\d]` | The first character of the range |
| `assertion in character class` | `[\b]` | The `\` |
| `unclosed ASCII class` | `[[:alpha:x]` | After the second `:` |
| `unknown ASCII class` | `[[:none:]]` | After the class |
| `byte dot can split UTF-8` | `(?-u).` | The `.` |
| `negative byte escape can split UTF-8` | `(?-u)\D` | The `\` |
| `Unicode property requires Unicode mode` | `(?-u)\pL` | The `\` |
| `invalid UTF-8 escape` | `(?-u)\xff` | The `\` |
| `byte class can split UTF-8` | `(?-u)[^a]` | The outermost `[` |

Both errors implement `StructuredError` of `thin-rust-error`.

## Bounds

- **Compilation.** The instructions and sets of a program take at most the bytes of
  `RegexBuilder::size_limit`, 10 MiB at first. The parser counts at most 32 MiB for
  the source, the nodes and the sets; the memory in use can be about twice that while
  a list grows. Both count the sizes of the target, so a pattern near a limit can pass
  on a 32-bit target and not on a 64-bit one.
- **Instructions.** A program has at most one instruction for each character, set or
  condition, two for each numbered group, one for each `|`, `+`, `?` and `*`, one more
  for a `*` whose operand can match the empty text, and one for the end. Alternatives
  of single characters are one set. `x{n,m}` counts as `n` times `x` and `m - n` times
  `x?`, and `x{n,}` as `n` times `x` with one `+`, or as `x*` for zero.
- **One search.** `try_is_match` takes at most `I * (n + 2) + 1` steps for `I`
  instructions and a text of `n` bytes. The other searches do the same work without
  counting it, and may first look for a required character and try one pass. A program
  with more offsets of groups than one pass holds repeats the search for each block of
  them.
- **All matches.** Each match of an iterator, of `split` and of a replacement is a
  search of its own, so the time for all of them can reach the number of matches times
  the length of the text. With `[^z]*z|a` on a run of `a` it does, because each search
  reads on to the end.
- **A shared budget.** `try_is_match` draws on `MatchLimits`, which bounds the steps
  over many searches and the states at one time. It refuses with `MatchLimit` where
  the next step does not fit. The walks draw on no budget of their own. A caller that
  takes patterns or texts from outside charges the rest of the text before each match:

```rust
use thin_rust_regex::{MatchLimit, MatchLimits, Regex};

fn count(pattern: &Regex, text: &str, limits: &mut MatchLimits) -> Result<usize, MatchLimit> {
    let mut matches = pattern.find_iter(text);
    let (mut at, mut found) = (0, 0);
    loop {
        limits.admit((text.len() - at) as u64 + 1, 1)?;
        let Some(next) = matches.next() else {
            return Ok(found);
        };
        at = next.end();
        found += 1;
    }
}

let text = "a".repeat(1_000);
let mut limits = MatchLimits { steps: 100_000, states: 1 };
assert_eq!(count(&Regex::new("a+").unwrap(), &text, &mut limits), Ok(1));
assert!(count(&Regex::new("[^z]*z|a").unwrap(), &text, &mut limits).is_err());
```

The charge is the most that a search can read, so the budget also refuses a walk of
many short matches over a long text, as `a` over a long run of `a`. Such a step stands
for at most a fixed multiple of the instructions of the program, which
`RegexBuilder::size_limit` bounds. `splitn` and `replacen` bound the number of
matches instead.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate. The
generated tables in `src/blocks.rs` and `src/unicode/tables.rs` derive from
Unicode data and are also under `Unicode-3.0`, whose text is in `LICENSE-UNICODE`.
