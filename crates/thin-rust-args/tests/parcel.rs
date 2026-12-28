// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The acceptance command of the argument contract, row by row.

#![forbid(unsafe_code)]

mod parcel_spec;

use std::ffi::OsString;

use parcel_spec::{META, Mode, spec};
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_args::{
    Arg, Kind, Outcome, Parsed, Spec, UsageError, UsageKind, Variant, parse_spec,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn run(tokens: &[&str]) -> Result<Parsed, Outcome> {
    let tokens: Vec<OsString> = tokens.iter().map(OsString::from).collect();
    parse_spec(&tokens, &META, &spec())
}

type Packed = (bool, Vec<String>, Option<Mode>, Vec<String>);

/// The observations of an accepted `pack`: quiet, tags, mode and paths.
fn pack(tokens: &[&str]) -> Option<Packed> {
    let parsed = run(tokens).ok()?;
    let pack = parsed.subcommand().ok()?;
    let found = &pack.matches;
    let paths = found
        .paths("path")
        .iter()
        .map(|path| path.to_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    Some((
        found.flag("quiet"),
        found.strings("tag").ok()?,
        found.choice::<Mode>("mode").ok()?,
        paths,
    ))
}

fn refusal(tokens: &[&str]) -> Option<Box<UsageError>> {
    match run(tokens) {
        Err(Outcome::Usage(refusal)) => Some(refusal),
        _ => None,
    }
}

fn texts(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

#[test]
fn accepted_lines_keep_values_and_their_order() {
    assert_eq!(pack(&["pack"]), Some((false, vec![], None, vec![])));
    assert_eq!(
        pack(&[
            "pack",
            "-q",
            "--tag=a",
            "--tag",
            "b",
            "--mode=small",
            "file"
        ]),
        Some((
            true,
            texts(&["a", "b"]),
            Some(Mode::Small),
            texts(&["file"])
        )),
    );
    // An attached value splits at the first `=`, and an empty one is a value.
    let (_, tags, ..) = pack(&["pack", "--tag=", "--tag=x=y"]).expect("accepted");
    assert_eq!(tags, texts(&["", "x=y"]));
    // After `--` every token is a path, another `--` included.
    assert_eq!(
        pack(&["pack", "--", "-q", "--mode=x", "--"]),
        Some((false, vec![], None, texts(&["-q", "--mode=x", "--"]))),
    );
    // An attached value may look like an option, and a lone hyphen is a value.
    let (quiet, tags, ..) = pack(&["pack", "--tag=--quiet", "--tag", "-"]).expect("accepted");
    assert!(!quiet);
    assert_eq!(tags, texts(&["--quiet", "-"]));
}

#[test]
fn a_missing_value_points_at_its_option_before_the_next_token_is_read() {
    for line in [
        &["pack", "--mode"][..],
        &["pack", "--tag", "--", "file"],
        &["pack", "--mode", "--quiet"],
    ] {
        let refusal = refusal(line).expect("a refusal");
        assert!(
            matches!(refusal.kind, UsageKind::MissingValue { .. }),
            "{line:?}"
        );
        assert_eq!(refusal.index, Some(1), "{line:?}");
        assert_eq!(refusal.command, "parcel pack");
    }
    let UsageKind::MissingValue { legal, .. } =
        refusal(&["pack", "--mode"]).expect("a refusal").kind
    else {
        unreachable!("checked above")
    };
    assert_eq!(legal, texts(&["fast", "small"]));
}

#[test]
fn a_refused_value_points_at_the_token_that_holds_it() {
    let separate = refusal(&["pack", "--mode", "invalid"]).expect("a refusal");
    assert_eq!(separate.index, Some(2));
    let attached = refusal(&["pack", "--mode=faster"]).expect("a refusal");
    assert_eq!(attached.index, Some(1));
    let UsageKind::InvalidValue { value, legal, .. } = attached.kind else {
        panic!("expected a refused value");
    };
    assert_eq!(value, "faster");
    assert_eq!(legal, texts(&["fast", "small"]));
}

#[test]
fn a_help_request_for_an_unknown_command_points_at_its_name() {
    let refusal = refusal(&["help", "pack", "bogus"]).expect("a refusal");
    assert_eq!(refusal.index, Some(2));
    assert!(matches!(
        refusal.kind,
        UsageKind::UnknownSubcommand { ref name } if name == "bogus"
    ));
}

#[test]
fn a_refusal_renders_what_was_wrong_and_what_is_accepted() {
    let refusal = refusal(&["pack", "--mode", "invalid"]).expect("a refusal");
    assert_eq!(
        refusal.to_string(),
        "error: the value 'invalid' for --mode <MODE> is not one of the accepted values\n  \
         allowed: fast, small\n\nThe option --help shows the full description.\n"
    );
}

#[test]
fn a_repeated_singleton_names_both_positions() {
    let refusal = refusal(&["pack", "-q", "--quiet"]).expect("a refusal");
    assert_eq!(refusal.index, Some(2));
    assert!(matches!(refusal.kind, UsageKind::Repeated { first: 1, .. }));
}

#[test]
fn unknown_names_are_refused_without_abbreviation() {
    let option = refusal(&["pack", "--qui"]).expect("a refusal");
    assert_eq!(option.index, Some(1));
    assert!(matches!(
        option.kind,
        UsageKind::UnknownArgument { ref argument } if argument == "--qui"
    ));
    let command = refusal(&["packs"]).expect("a refusal");
    assert_eq!(command.index, Some(0));
    assert_eq!(command.command, "parcel");
    assert!(matches!(
        command.kind,
        UsageKind::UnknownSubcommand { ref name } if name == "packs"
    ));
    // After `--` no token names a subcommand.
    let literal = refusal(&["--", "pack"]).expect("a refusal");
    assert_eq!(literal.index, Some(1));
    assert!(matches!(literal.kind, UsageKind::UnknownArgument { .. }));
}

const PACK_HELP: &str = "\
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
";

#[test]
fn help_and_version_are_actions_with_exact_text() {
    assert!(matches!(
        run(&["--version"]),
        Err(Outcome::Version(text)) if text == "parcel 1.0.0\n"
    ));
    match run(&["pack", "--help"]) {
        Err(Outcome::Help(text)) => assert_eq!(text, PACK_HELP),
        other => panic!("expected help, found {other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn a_unix_path_keeps_its_bytes_and_a_text_value_refuses_them() {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    let bytes = OsString::from_vec(vec![0x61, 0xff, 0x62]);
    let line = ["pack".into(), "--".into(), bytes.clone()];
    let parsed = parse_spec(&line, &META, &spec()).expect("a path takes any bytes");
    let paths = parsed.subcommand().expect("pack").matches.paths("path");
    assert_eq!(paths[0].as_os_str().as_bytes(), [0x61, 0xff, 0x62]);

    let declaration = flat(vec![
        Arg::new("file", Kind::Multiple, "PATH", "")
            .long("file")
            .binary(),
    ]);
    let prepared = declaration.prepare().expect("native files");
    let args = [
        OsString::from_vec(b"--file=\xff".to_vec()),
        "--file=ok".into(),
    ];
    let tree = prepared.parse_borrowed(&args, &META).expect("native bytes");
    assert!(
        matches!(&tree.occurrences[0].value, Some(std::borrow::Cow::Borrowed(v)) if v.as_bytes() == [0xff])
    );
    let found = prepared.parse(&args, &META).expect("native bytes").matches;
    assert_eq!(
        found
            .paths_iter("file")
            .next()
            .expect("path")
            .as_os_str()
            .as_bytes(),
        [0xff]
    );
    let mut values = found.texts("file");
    assert!(values.next().expect("first").is_err());
    assert_eq!(values.next(), Some(Ok("ok")));
    drop(values);
    assert_eq!(
        found
            .into_values_os("file")
            .next()
            .expect("first")
            .as_bytes(),
        [0xff]
    );

    let line = ["pack".into(), "--tag".into(), bytes];
    let Err(Outcome::Usage(refusal)) = parse_spec(&line, &META, &spec()) else {
        panic!("a text value refuses bytes that are not UTF-8");
    };
    assert!(matches!(refusal.kind, UsageKind::InvalidUtf8 { .. }));
    assert_eq!(refusal.index, Some(2));
}

#[cfg(unix)]
#[test]
fn an_option_token_that_is_not_utf8_is_never_taken_as_a_path() {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    let token = |bytes: &[u8]| OsString::from_vec(bytes.to_vec());
    let kind_of = |line: &[OsString], declaration: &Spec| {
        let Err(Outcome::Usage(refusal)) = parse_spec(line, &META, declaration) else {
            panic!("the line must be refused");
        };
        (refusal.kind, refusal.index)
    };

    let attached = ["pack".into(), token(b"--tag=a\xffb")];
    let (kind, index) = kind_of(&attached, &spec());
    assert!(matches!(kind, UsageKind::InvalidUtf8 { .. }));
    assert_eq!(index, Some(1));

    let unknown = ["pack".into(), token(b"--nope\xff")];
    let (kind, index) = kind_of(&unknown, &spec());
    assert!(matches!(kind, UsageKind::UnknownArgument { .. }));
    assert_eq!(index, Some(1));

    let declaration = flat(vec![
        option("out", "out").binary(),
        Arg::new("path", Kind::Positional, "PATH", "").binary(),
    ]);
    let line = [token(b"--out=a\xffb")];
    let parsed = parse_spec(&line, &META, &declaration).expect("a binary value takes any bytes");
    let out = parsed.matches.paths("out");
    assert_eq!(out[0].as_os_str().as_bytes(), [0x61, 0xff, 0x62]);
    let prepared = declaration.prepare().expect("binary option");
    let mut workspace = prepared.workspace();
    let view = workspace.parse(&line, &META).expect("binary path");
    let file = view.occurrences().next().expect("out");
    assert_eq!(file.value.as_deref(), Some(out[0].as_os_str()));
    assert_eq!(parsed.matches.paths("path").len(), 0);

    let (kind, index) = kind_of(&["--out".into(), token(b"--quiet\xff")], &declaration);
    assert!(matches!(kind, UsageKind::MissingValue { .. }));
    assert_eq!(index, Some(0));
}

fn option(id: &'static str, long: &'static str) -> Arg {
    Arg::new(id, Kind::Value, "VALUE", "").long(long)
}

fn flat(args: Vec<Arg>) -> Spec {
    Spec {
        args,
        groups: Vec::new(),
        subcommands: None,
    }
}

/// A root command with the one subcommand `name`, which declares `args`.
fn nested(name: &'static str, args: Vec<Arg>) -> Spec {
    Spec {
        args: Vec::new(),
        groups: Vec::new(),
        subcommands: Some(vec![Variant {
            name,
            summary: "",
            details: "",
            spec: flat(args),
        }]),
    }
}

#[test]
fn equal_identifiers_in_two_commands_do_not_stand_in_for_each_other() {
    let mut declaration = nested("x", vec![option("p", "path").required()]);
    declaration.args.push(option("p", "profile").global());
    assert!(declaration.validate().is_ok());
    let line = ["--profile".into(), "1".into(), "x".into()];
    let Err(Outcome::Usage(refusal)) = parse_spec(&line, &META, &declaration) else {
        panic!("the required option of the subcommand is missing");
    };
    assert!(matches!(refusal.kind, UsageKind::MissingRequired { .. }));
    let line = ["x".into(), "--path".into(), "a".into()];
    assert!(parse_spec(&line, &META, &declaration).is_ok());
    let prepared = declaration.prepare().expect("distinct options");
    let line = ["x", "--path=a", "--profile", "b"].map(OsString::from);
    let tree = prepared.parse_borrowed(&line, &META).expect("both owners");
    let child = tree.sub.expect("x");
    assert_eq!(tree.occurrences[0].index, Some(2));
    assert_eq!(
        tree.occurrences[0].value.as_deref(),
        Some(line[3].as_os_str())
    );
    assert_eq!(child.occurrences[0].index, Some(1));
    assert!(
        matches!(&child.occurrences[0].value, Some(std::borrow::Cow::Borrowed(v)) if *v == "a")
    );
    let line = ["--profile=1", "x", "--path=a", "--profile=2"].map(OsString::from);
    let Err(Outcome::Usage(error)) = prepared.parse_borrowed(&line, &META) else {
        panic!("a repeated global is refused")
    };
    assert_eq!(error.index, Some(3));
    assert!(matches!(error.kind, UsageKind::Repeated { first: 0, .. }));
}

#[test]
fn a_faulty_declaration_is_refused_before_any_argument_is_read() {
    let faulty = [
        flat(vec![option("a", "same"), option("b", "same")]),
        flat(vec![option("a", "one"), option("a", "two")]),
        flat(vec![
            option("a", "one").short('x'),
            option("b", "two").short('x'),
        ]),
        flat(vec![option("a", "one").short('h')]),
        flat(vec![option("a", "one").short('V')]),
        flat(vec![option("a", "help")]),
        flat(vec![Arg::new("a", Kind::Value, "VALUE", "")]),
        flat(vec![Arg::new("a", Kind::Positional, "A", "").long("a")]),
        flat(vec![
            Arg::new("a", Kind::Positional, "A", "").many(),
            Arg::new("b", Kind::Positional, "B", ""),
        ]),
        flat(vec![option("a", "one").requires(&["absent"])]),
        flat(vec![option("a", "-one")]),
        flat(vec![option("a", "one").short('7')]),
        nested("m", vec![option("a", "one").global()]),
        nested("", Vec::new()),
        nested("-m", Vec::new()),
    ];
    for (position, declaration) in faulty.iter().enumerate() {
        // Even a help request does not reach a faulty declaration.
        let Err(Outcome::Usage(refusal)) = parse_spec(&["--help".into()], &META, declaration)
        else {
            panic!("declaration {position} must be refused");
        };
        assert!(
            matches!(refusal.kind, UsageKind::Declaration { .. }),
            "declaration {position}"
        );
        assert_eq!(refusal.index, None);
    }
    assert!(spec().validate().is_ok());
}

#[test]
fn a_short_name_takes_its_value_from_the_next_token() {
    let declaration = flat(vec![option("out", "out").short('o')]);
    let line = ["-o".into(), "file".into()];
    let parsed = parse_spec(&line, &META, &declaration).expect("the short form is accepted");
    assert_eq!(parsed.matches.string("out").as_deref(), Ok("file"));
    assert_eq!(parsed.matches.occurrences()[0].index, Some(0));
    // A short name takes no attached value and does not combine with another.
    for token in ["-ofile", "-o=file", "-oo"] {
        let Err(Outcome::Usage(refusal)) = parse_spec(&[token.into()], &META, &declaration) else {
            panic!("{token} must be refused");
        };
        assert!(matches!(refusal.kind, UsageKind::UnknownArgument { .. }));
    }
}

#[test]
fn prepared_parses_distinguish_absent_bare_empty_and_default_values() {
    let declaration = flat(vec![
        Arg::new("log", Kind::Optional, "FILE", "")
            .long("log")
            .requires(&["mode"]),
        option("mode", "mode").default_value("quiet"),
    ]);
    let prepared = declaration.prepare().expect("valid options");
    let defaulted = prepared.parse_borrowed(&[], &META).expect("defaults");
    assert_eq!(defaulted.occurrences.len(), 1);
    assert_eq!(defaulted.occurrences[0].index, None);
    assert_eq!(defaulted.occurrences[0].id, "mode");
    let Err(Outcome::Usage(error)) = prepared.parse(&["--log".into()], &META) else {
        panic!("a default cannot satisfy a requirement")
    };
    assert!(matches!(error.kind, UsageKind::Requires { .. }));
    let mut workspace = prepared.workspace();
    for (token, value) in [("--log", None), ("--log=", Some(""))] {
        let line = [token, "--mode=loud"].map(OsString::from);
        let parsed = prepared
            .parse_borrowed(&line, &META)
            .expect("supplied mode");
        assert_eq!(
            parsed.occurrences[0].value.as_deref(),
            value.map(std::ffi::OsStr::new)
        );
        let view = workspace.parse(&line, &META).expect("supplied mode");
        let log = view.occurrences().next().expect("log option");
        assert_eq!(log.value, parsed.occurrences[0].value);
    }
}

#[test]
fn prepared_help_appends_and_reads_current_choices() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SECOND: AtomicBool = AtomicBool::new(false);
    let declaration = flat(vec![
        option("mode", "mode")
            .possible(|| {
                vec![(
                    if SECOND.load(Ordering::Relaxed) {
                        "later"
                    } else {
                        "first"
                    },
                    "",
                )]
            })
            .checked(|text| {
                if text
                    == (if SECOND.load(Ordering::Relaxed) {
                        "later"
                    } else {
                        "first"
                    })
                {
                    Ok(())
                } else {
                    Err("unavailable".into())
                }
            }),
    ]);
    let prepared = declaration.prepare().expect("dynamic choices");
    let mut workspace = prepared.workspace();
    let initial_choice = ["--mode=first".into()];
    assert!(workspace.parse(&initial_choice, &META).is_ok());
    let help = ["--help".into()];
    let Err(Outcome::Help(initial)) = workspace.parse(&help, &META) else {
        panic!("help before a change")
    };
    assert!(initial.contains("first"));
    let mut out = String::from("prefix");
    prepared.help_into(&META, true, &mut out);
    assert!(out.starts_with("prefix"));
    assert!(out.contains("first"));
    SECOND.store(true, Ordering::Relaxed);
    let Err(Outcome::Usage(error)) = workspace.parse(&initial_choice, &META) else {
        panic!("the former mode is unavailable")
    };
    assert!(matches!(&error.kind, UsageKind::InvalidValue { legal, .. } if legal == &["later"]));
    let offset = out.len();
    prepared.help_into(&META, true, &mut out);
    let Err(Outcome::Help(expected)) = parse_spec(&["--help".into()], &META, &declaration) else {
        panic!("expected help")
    };
    assert_eq!(out.get(offset..), Some(expected.as_str()));
    assert!(expected.contains("later"));
    let Err(Outcome::Help(current)) = workspace.parse(&help, &META) else {
        panic!("help after a change")
    };
    assert_eq!(current, expected);
}

#[test]
fn a_warm_workspace_reuses_storage_after_a_refusal() {
    let mut declaration = spec();
    declaration.args.push(
        option("profile", "profile")
            .global()
            .default_value("default"),
    );
    let prepared = declaration.prepare().expect("valid parcel");
    let mut workspace = prepared.workspace();
    let mut line =
        Vec::from(["pack", "--profile", "p", "--mode=small", "--tag=a=b"].map(OsString::from));
    line.extend((0..126).map(|_| OsString::from("path")));
    let startup = CurrentThreadWindow::open();
    workspace.parse(&line, &META).expect("warm buffers");
    let startup = startup.close();
    let invalid = ["pack", "--mode", "unknown"].map(OsString::from);
    let Err(Outcome::Usage(error)) = workspace.parse(&invalid, &META) else {
        panic!("invalid mode")
    };
    assert_eq!(error.index, Some(2));
    let empty = ["pack".into()];
    let warm = CurrentThreadWindow::open();
    for _ in 0..16 {
        let root = workspace.parse(&line, &META).expect("repeated parse");
        assert_eq!(root.name(), "parcel");
        let profile = root.occurrences().next().expect("profile");
        assert_eq!(profile.index, Some(1));
        assert_eq!(profile.value.as_deref(), Some(line[2].as_os_str()));
        let child = root.subcommand().expect("pack");
        assert_eq!(child.name(), "pack");
        assert!(child.subcommand().is_none());
        {
            let mut values = child.occurrences();
            assert_eq!(values.len(), 128);
            for text in ["small", "a=b"] {
                let item = values.next().expect("attached option");
                assert!(matches!(item.value, Some(std::borrow::Cow::Borrowed(v)) if v == text));
            }
            assert!(values.all(|item| item.value.as_deref() == Some(line[5].as_os_str())));
        }
        workspace.clear();
        let root = workspace.parse(&empty, &META).expect("default only");
        assert_eq!(root.subcommand().expect("pack").occurrences().len(), 0);
        let default = root.occurrences().next().expect("default");
        assert_eq!(default.index, None);
        assert_eq!(
            default.value.as_deref(),
            Some(std::ffi::OsStr::new("default"))
        );
    }
    let warm = warm.close();
    assert_eq!(
        (
            warm.allocations,
            warm.requested_bytes,
            warm.retained_bytes,
            warm.peak_working_bytes
        ),
        (0, 0, 0, 0)
    );
    let released = CurrentThreadWindow::open();
    workspace.release();
    assert_eq!(released.close().retained_bytes, -startup.retained_bytes);
    assert!(workspace.parse(&empty, &META).is_ok());
}
