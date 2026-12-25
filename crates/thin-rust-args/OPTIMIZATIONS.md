<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-args`

The parser reads one command line. See the [README](README.md) for the
declaration model.

## Automatic

- One walk over the arguments matches each token against the declared
  names. No second description of the command is built: the same
  declaration gives the help text, the version line, the legal values in a
  refusal and the parsed tree.
- Parsing reads no environment and no file, so its cost does not depend on
  the host.
- `parse_spec` checks the whole declaration on every call, before the
  first token. The check compares each argument with the earlier
  arguments of its command and the global arguments of the root, and
  looks up each identifier a relation names among all declared ones.

## Opt-in

A caller that parses many command lines builds one `Spec` and passes it to
`parse_spec` each time. `parse` builds the `Spec` of its `Node` on every
call.

## Maximum throughput

Share the `Spec`. Read values from `Matches` once and keep the typed
result. Help text is built only when help is requested or a refusal needs
a usage line.

## Minimum memory

`Parsed` owns a copy of each supplied value. Drop it once the typed
command is built. A `Spec` holds only static text and function pointers
besides its vectors.

## Trade-offs

Declarations are data built at run time, so a fault in one appears when
the command starts and not when it compiles. Help text and refusals
allocate strings. A legal-value list is rebuilt from its function each
time help or a refusal needs it.
