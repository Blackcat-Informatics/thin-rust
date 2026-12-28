<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Command-line parsing

`thin-rust-args` takes a command description and a borrowed slice of
`OsString` arguments. The host supplies the program name separately.
The only library dependency is [thin-rust-error](error.md).

## Origin and references

`thin-rust-args` moves `purrdf-args` under the
[move procedure](../../PLAN.md#move-code-with-a-verified-origin). Record the
donor revision, paths and origin review in the
[contribution inventory](../../PROVENANCE.md#library-contributions).
The public descriptions of
[OsStr](https://doc.rust-lang.org/1.101.0/std/ffi/struct.OsStr.html) and
[OsString](https://doc.rust-lang.org/1.101.0/std/ffi/struct.OsString.html)
from Rust 1.101.0 define native string semantics. No material from those
references ships in the crate. The cases below define an original example
command. Establish any additional consumer requirements by observing each
real command before switching callers.

## Observable contract

One declaration determines command names, options, positional arguments,
cardinality, choices, help and version output. Validate the description
before reading arguments. Reject conflicting names, aliases or declarations.
Return a parsed invocation, a request for help or version text, or a typed
refusal. Keep environment access, terminal width, output streams, colours,
filesystem operations and process exit decisions in the host.

Match names and aliases exactly in their active command. Count argument
positions from zero in the supplied slice. Preserve native values and the
order of repeated options. Split an attached long value at the first `=`.
An explicit empty value differs from a missing value. A value-taking
option consumes the next token unless it starts with a hyphen and
contains another character. This includes `--`. Refuse the missing
value at the option before interpreting the next token. A lone `-` is a
value. Use the attached form to pass a literal value such as `--quiet`.
Outside a pending value, `--` ends option and subcommand recognition.
No shell expansion, argument file loading or implicit Unicode replacement
occurs.

Use stable refusal codes with the argument index, offending token and
command path where applicable. Expose the expected value or ordered choices
for value errors. For a repeated singleton, include the first occurrence.
For a missing value, point to the option that needs it. For an invalid
value, point to the token containing it. Report the first
invalid input without returning a partly successful invocation.

## Reusing a declaration

`Spec::prepare` validates the full tree before parsing. The prepared parser
borrows the declaration immutably. Its owned and borrowed parses preserve
the same command ownership, ordering, indices, live check and choice
functions, help text and first refusal as `parse_spec`. Check relations on
supplied arguments before adding defaults. Record a default without a token
index. Keep a bare optional occurrence distinct from an absent argument and
from a supplied empty value. Value iterators omit bare occurrences.

`parse_borrowed` borrows values from the argument slice or static text.
A Windows option with an attached non-Unicode value returns an owned value
with the same wide units. `help_into` appends root help to caller storage.

A `PreparedSpec` can lend its declaration and index to a `ParseWorkspace`.
Each successful workspace parse returns a `ParsedView` borrowing the workspace
and the current argument list. Its occurrence iterator preserves bare values,
native units, defaults and naming indices. The workspace owns attached
non-Unicode values on Windows. It retains no borrow of an argument list
between calls. A refusal leaves it ready for another parse. `clear` drops
results and retains capacity at each command depth. `release` frees that
capacity and leaves the workspace bound to the same declaration.

## Acceptance command

Declare `parcel` version `1.0.0` with subcommand `pack`. Its options in
order are flag `-q` or `--quiet`, repeatable `--tag TEXT` and singleton
`--mode MODE` with choices `fast` and `small`. A short name is one letter
and takes its value from the next token. It accepts zero or more
native `PATH` values. Accept help and version requests as separate actions.
The following rows show tokens after the program name.

| Tokens | Expected observation |
| --- | --- |
| `pack` | Select `pack` with an unset flag, no tags, no explicit mode and no paths. |
| `pack -q --tag=a --tag b --mode=small file` | Set quiet, return tags `a` then `b`, mode `small` and path `file`. |
| `pack --tag= --tag=x=y` | Return the empty string and `x=y`. |
| `pack -- -q --mode=x --` | Return three literal paths, preserving order. |
| `pack --mode` | `usage-missing-value` at index 1 for `--mode`. |
| `pack --tag -- file` | `usage-missing-value` at index 1 before interpreting the terminator. |
| `pack --mode --quiet` | `usage-missing-value` at index 1 before setting the flag. |
| `pack --tag=--quiet --tag -` | Return tags `--quiet` and `-`. Leave quiet unset. |
| `pack --mode invalid` | `usage-invalid-value` at index 2, the separate value token. |
| `pack --mode=faster` | `usage-invalid-value` at index 1 with choices `fast` then `small`. |
| `pack -q --quiet` | `usage-repeated` at index 2 with first index 1. |
| `pack --qui` | `usage-unknown-argument` at index 1. Do not accept an abbreviation. |
| `packs` | `usage-unknown-subcommand` at index 0. |
| `-- pack` | `usage-unknown-argument` at index 1. A token after `--` names no subcommand. |
| `--version` | Version action with the bytes of `parcel 1.0.0` followed by one LF. |
| `pack --help` | Help action with the usage and options below, including the final LF. |

```text
Usage: parcel pack [OPTIONS] [PATH]...

Arguments:
  [PATH]...

Options:
  -q, --quiet

      --tag <TEXT>

      --mode <MODE>
          allowed: fast, small
  -h, --help
          Show this help text
  -V, --version
          Print the program version
```

The `[PATH]...` line ends with two spaces, and each empty line under an
option holds ten spaces: the place of help text the acceptance command
does not declare.

A refusal has code `usage`. Its `kind` record carries one of the codes
above, and its `index` and `command` fields carry the argument position
and the command path. The crate README lists every code with its fields.

Declare a faulty command and request help. Each of these is refused with
`usage-declaration` before any argument is read: a long name, a short name
or an identifier declared twice, the short names `h` and `V`, a short
name that is not one ASCII letter, the long names `help` and `version`, a
long name that starts with a hyphen, a global argument below the root
command, an option without a long name, a positional with an option name,
a repeating positional that is not last, a subcommand whose name is
empty, starts with a hyphen or holds a space, and a relation that names
no declared argument.

Give a root command and its subcommand each an argument with the same
identifier, and require the subcommand's. Supplying only the root's is
refused with `usage-missing-required`.

Request `help pack bogus`. The refusal is `usage-unknown-subcommand` at
index 2.

## Target boundaries

- On Unix, pass the byte sequence `61 ff 62` as a path after `pack --`.
  Recover the same bytes. At a text-only value, return a typed encoding
  error with its original argument index, for a separate value and for
  one attached with `=`. Refuse an undeclared option token that is not
  UTF-8 as `usage-unknown-argument`, and refuse `--out` followed by such
  a token as `usage-missing-value`.
- On Windows, construct a path from UTF-16 units `0061 d800 0062`. Parse
  it after `pack --` and compare the returned wide units exactly. Also
  exercise a path containing spaces and a leading hyphen and the refusal
  for the unpaired surrogate in a text-only value.
- On WebAssembly, supply tokens in memory. Exercise a successful repeated
  option, the terminator and an invalid choice. Compare typed observations
  with the native run. No process or operating system imports are necessary.

Before migration, compare accepted invocations, help bytes, stream selection
and exit status in each real command. Record differences against the
consumer contract. Keep the synthetic command independent of those programs.
