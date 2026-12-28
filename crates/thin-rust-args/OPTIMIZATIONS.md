<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-args`

The parser reads one command line. See the [README](README.md) for the
declaration model.

## Resources

Prepare a command once. Reuse a parse workspace and borrow its successful
results until the next parse. Release retained capacity after large
invocations.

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
- A command stores occurrences in arrival order. A cursor advances through
  positional declarations. One word per argument records the first supplied
  token for repetition and relation checks.

## Opt-in

Call `parse_spec` directly for a single invocation. For repeated calls,
`Spec::prepare` validates once and builds a sorted index of identifiers and
option names for each command. The index borrows static names. The prepared
parser borrows the declaration. Use `parse` on it for an owned tree and
`parse_borrowed` to keep native values in the supplied argument list.

For repeated calls that consume the result before parsing again, create one
`prepared.workspace()`. The workspace reuses command, first-occurrence and
result buffers. Its view reads values from the current input or static text
and borrows any native value the workspace has to own.

## Maximum throughput

Read each result once. Use `into_values_os` to transfer ownership and
`into_occurrences` to keep bare options and token positions. Reuse a
`String` with `help_into`. Choice functions can return different answers
between calls and run when the help or error needs them.

## Minimum memory

The table gives allocation calls and requested bytes for a single operation.
One declaration has a repeatable `--tag` and a repeating native positional.
The larger one adds 62 switches. Each positional is `abc` and each attached
option is `--tag=abc`. The counted window excludes the declaration and input
and includes the returned tree or index.

| Operation | Two arguments | 64 arguments |
| --- | ---: | ---: |
| Prepare once | 2 / 160 | 2 / 5,088 |
| Direct empty invocation | 3 / 184 | 3 / 1,640 |
| Direct, 128 positionals or 128 options | 137 / 14,680 | 137 / 16,136 |
| Prepared owned, 128 positionals | 136 / 14,616 | 136 / 15,112 |
| Prepared borrowed, 128 positionals | 8 / 14,232 | 8 / 14,728 |
| Read 128 paths with `paths_iter` | 0 / 0 | 0 / 0 |
| Move 128 values with `into_values_os` | 0 / 0 | 0 / 0 |
| Append long help with 4,096 bytes available | 0 / 0 | 0 / 0 |

The two-argument owned tree retains 7,552 bytes for 128 values. The
borrowed tree retains 7,168 bytes and needs the original arguments alive.
At version 0.1.0 the same direct empty invocation took three calls and 136
bytes, 128 positionals took 272 calls and 37,928 bytes, and 128 options
took 144 calls and 33,832 bytes. The first occurrence table adds fixed
storage, which matters on empty lines. The cursor removes the temporary
list of declarations for each positional.

The measurements use `thin-rust-alloc-probe` on one thread on a Ryzen AI
Max+ 395 with 93 GiB on x86-64 Linux. Rust `1.103.0-nightly`
(`47a8f579a`) uses optimization level 3 and the default target features.
The libraries use the versions in the respective workspace lock files.

The workspace test in `tests/parcel.rs` measures a root with one global
option and a child with 128 occurrences. The first successful call to
version 0.1.2 requests 14,792 bytes in 10 allocator calls. Peak and retained
storage are both 7,848 bytes. After a refusal, 16 pairs of complete and
default-only invocations, including reading the views and clearing results,
request zero bytes in zero allocator calls. The window excludes the prepared
index, the inputs and the refusal. Releasing the workspace returns all
7,848 bytes. The same machine, compiler and profiler as above apply.

A deeper path, a wider declaration or more occurrences at a depth can grow
the buffers. Calls to checks and choices may allocate. An attached
non-Unicode option on Windows needs owned storage.

## Trade-offs

Declarations are data built at run time, so a fault in one appears when
the command starts and not when it compiles. Help text and refusals
allocate strings. A legal-value list is rebuilt from its function each
time help or a refusal needs it.
