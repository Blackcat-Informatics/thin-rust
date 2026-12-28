<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-args

A declarative command-line parser. A command is declared once as data, and
that declaration drives parsing, help text, the version line and typed
usage refusals. Parsing reads only the `OsString` arguments the caller
supplies. It reads no environment, terminal or file, so the same arguments
give the same outcome on every host.

The only dependency is `thin-rust-error`. The crate has no unsafe code and
builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-args = "0.1.1"
```

## Declaring a command

A `Spec` lists `Arg` declarations, exclusive `Group`s and, for a command
that takes subcommands, its `Variant`s. An `Arg` has an identifier, a
`Kind` and a value placeholder, and builder methods set the rest.

| `Kind` | Written as | Repeats |
| --- | --- | --- |
| `Switch` | `--name` | No |
| `Value` | `--name VALUE` or `--name=VALUE` | No |
| `Optional` | `--name` or `--name=VALUE` | No |
| `Multiple` | `--name VALUE` or `--name=VALUE` | Yes, in the order written |
| `Positional` | A bare token, filling the next slot | One value per slot |

`short` gives an option a one-letter alias, written `-x`, that takes its
value from the next token. `many` lets the last positional take every
remaining value. `h` and `V` belong to help and version.

`parse_spec` walks the arguments through a `Spec` and returns a `Parsed`
tree of `Matches`. `parse` does the same for a type that implements `Node`
and builds the typed command from the tree. `ValueChoice` names the legal
values of a closed set.

## Repeated use and ownership

Use `parse_spec` for a single invocation. Call `spec.prepare()` to validate
and index a declaration once. Its immutable borrow lasts as long as the
prepared parser. Each call still consults live checks and choices.

- `prepared.parse(&argv, &meta)` returns an owned `Parsed`. Read
  `matches.values_os(id)`, `paths_iter(id)` or `texts(id)` to borrow values.
  The last yields a result per value, so invalid text leaves later values
  available. Move values out with `into_values_os` or retain indices and bare
  options with `into_occurrences`.
- `prepared.parse_borrowed(&argv, &meta)` returns a `BorrowedParsed`.
  The occurrences borrow native arguments and static defaults. A non-Unicode
  value attached to a Windows option needs an owned native string.
- `let mut workspace = prepared.workspace();` creates reusable buffers.
  Call `workspace.parse(&argv, &meta)` and read the view with `name()`,
  `occurrences()` and `subcommand()`. Finish reading before the next parse.
  Each parse resets the current command path, including after a refusal.
  `clear()` discards results and keeps capacity. `release()` frees the buffers.
- `prepared.help_into(&meta, true, &mut text)` appends long root help.
  Pass `false` for short help. Clear the string between calls to replace it.

## Rules of the walk

- A name matches exactly. No abbreviation is accepted.
- An attached value splits at the first `=`. `--name=` is an empty value,
  which differs from a missing one.
- A separate value is the next token, unless that token starts with a
  hyphen and has another character. `allow_hyphen` lifts that limit for
  one argument. A lone `-` is a value.
- `--` ends option recognition. Every later token is a positional value.
- A value is text unless its argument is declared `binary`, which keeps
  the native encoding of a path.
- A token that starts with a hyphen is an option even when it is not
  UTF-8. `--name=VALUE` keeps the native encoding of the value on Unix and
  Windows. Any other such token is refused as an unknown argument.
- A relation names an argument of the same command, or else of the first
  command from the root that declares that identifier. Equal identifiers
  in two commands stay apart.
- `--help`, `-h`, `--version` and `-V` end the walk as `Outcome::Help` and
  `Outcome::Version`. A command with subcommands also accepts `help`, and
  given no argument at all it ends as `Outcome::HelpRequired` with its
  help text and exit status 2.

After `--` no token names a subcommand.

The declaration is checked before any argument is read. `Spec::validate`
refuses a name declared twice, a name reserved for help and version, a
long name that starts with a hyphen or holds a space or `=`, a short name
that is not one ASCII letter, a global argument below the root command, a
positional with an option name, an option without a long name, a repeating
positional that is not last, a subcommand whose name is empty, starts with
a hyphen or holds a space, and a relation that names no declared argument.
`parse_spec` returns that refusal as `UsageKind::Declaration`.

## Outcomes

`Outcome::Usage` carries a `UsageError`: the `UsageKind` with its fields
as data and the usage line of the command that refused. Its `Display`
form is the complete diagnostic. `Outcome::exit_code` gives 0 for help and
version and 2 for a refusal. The host writes the text and exits.

`UsageError`, `UsageKind` and `ArgError` implement
`thin_rust_error::StructuredError`.

| Code | Fields |
| --- | --- |
| `usage` | `kind`, a record; `usage`, a message; `index`, unsigned or absent; `command`, text |
| `usage-unknown-argument` | `argument` |
| `usage-unknown-subcommand` | `name` |
| `usage-missing-value` | `option`; `legal`, a list |
| `usage-unexpected-value` | `option`; `value` |
| `usage-invalid-utf8` | `option` |
| `usage-invalid-value` | `option`; `value`; `reason`, a message; `legal`, a list |
| `usage-repeated` | `option`; `first`, unsigned |
| `usage-requires` | `option`; `needs` |
| `usage-conflicts` | `option`; `other` |
| `usage-missing-required` | `options`, a list |
| `usage-missing-subcommand` | `command`; `subcommands`, a list |
| `usage-declaration` | `message` |
| `argument-value` | `message` |

`index` counts from zero in the supplied arguments. It names the option
for a missing value or a repetition and the token that holds the value for
a refused value. It is absent when the line as a whole is refused. `first`
is the position of the earlier occurrence. `command` is the path of the
command that refused, from the root.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0`. The three complete license texts
accompany the crate.
