---
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: CC-BY-4.0
name: thin-rust-args
description: Declare a Rust command line as data with thin-rust-args, read typed matches and test help, version and usage refusals without a process.
---

# Declare a command with thin-rust-args

Build one `Spec` and pass it the arguments after the program name. The crate
reads no environment, terminal or file. The host prints the text of an
`Outcome` and exits with `Outcome::exit_code`.

- Declare a path with `binary`, so that a name outside UTF-8 is accepted.
- Use `many` on the last positional for a list of inputs.
- Name a closed set of values with `ValueChoice`. The refusal then lists them.
- Implement `Node` and call `parse` to build a typed command. Use
  `parse_spec` for a single untyped walk.
- Call `prepare` once for repeated lines.

Names match exactly. A separate value that starts with a hyphen is refused
unless the argument has `allow_hyphen`; a lone `-` is always a value. Every token after `--` is positional.

```rust
use std::ffi::OsString;
use thin_rust_args::{Arg, Kind, Meta, Outcome, Spec, UsageKind, parse_spec};

#[test]
fn a_line_is_read_or_refused() {
    let meta = Meta { name: "pack", version: "0.1.0", about: "Pack files." };
    let spec = Spec {
        args: vec![
            Arg::new("level", Kind::Value, "N", "The effort.").long("level"),
            Arg::new("file", Kind::Positional, "FILE", "An input.").binary().many(),
        ],
        groups: Vec::new(),
        subcommands: None,
    };
    let line = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();

    let parsed = parse_spec(&line(&["--level=3", "--", "-a"]), &meta, &spec)
        .ok()
        .expect("accepted");
    assert_eq!(parsed.matches.strings("level"), Ok(vec!["3".to_owned()]));
    assert_eq!(parsed.matches.paths_iter("file").count(), 1);

    let refused = parse_spec(&line(&["--levl=3"]), &meta, &spec).err().expect("refused");
    assert_eq!(refused.exit_code(), 2);
    let Outcome::Usage(error) = refused else { panic!("expected a usage error") };
    assert!(matches!(error.kind, UsageKind::UnknownArgument { .. }));
    assert_eq!(error.index, Some(0));
}
```

Put the test in `tests/command_line.rs` and run
`cargo test --locked --test command_line`. Match on `UsageKind` and its
fields. The text of a refusal is for people.
