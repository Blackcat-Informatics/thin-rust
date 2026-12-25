// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The command line of the runner: what libtest takes and what it refuses.

#![forbid(unsafe_code)]
#![expect(clippy::expect_used, reason = "a case fails by a panic")]

use thin_rust_testkit::harness::{Action, Arguments, ColorChoice, Format, RunIgnored};

fn the_parser_accepts_the_libtest_flag_set() {
    let parsed = Arguments::parse([
        "name",
        "--exact",
        "--skip",
        "a",
        "--skip=b",
        "--list",
        "--format=terse",
        "--ignored",
        "--nocapture",
        "--show-output",
        "--color",
        "never",
        "--test-threads",
        "3",
        "-Z",
        "unstable-options",
        "-Zunstable-options",
    ])
    .expect("every libtest flag parses");
    assert_eq!(
        parsed,
        Arguments {
            filters: vec!["name".to_owned()],
            exact: true,
            skip: vec!["a".to_owned(), "b".to_owned()],
            action: Action::List,
            format: Format::Terse,
            run_ignored: RunIgnored::Only,
            nocapture: true,
            show_output: true,
            color: ColorChoice::Never,
            test_threads: Some(3),
        }
    );
    let quiet = Arguments::parse(["-q", "--include-ignored", "--no-capture", "--", "--literal"])
        .expect("parses");
    assert_eq!(quiet.format, Format::Terse);
    assert_eq!(quiet.run_ignored, RunIgnored::Yes);
    assert!(quiet.nocapture);
    assert_eq!(quiet.filters, ["--literal"]);
    let repeated = Arguments::parse(["--exact", "--exact", "--color=always", "--color=never"])
        .expect("a repeated option parses");
    assert!(repeated.exact);
    assert_eq!(repeated.color, ColorChoice::Never, "the last value counts");
    assert_eq!(
        Arguments::parse(["--list", "--help"])
            .expect("parses")
            .action,
        Action::Help,
        "help takes precedence over list"
    );
    assert_eq!(
        Arguments::parse(["-h"]).expect("parses").action,
        Action::Help
    );
    assert_eq!(
        Arguments::parse(Vec::<String>::new())
            .expect("parses")
            .action,
        Action::Run
    );
}

fn the_parser_refuses_what_libtest_refuses_and_accepts_the_neighbours() {
    let refusals: [(&[&str], &str); 9] = [
        (&["--frobnicate"], "Unrecognized option: 'frobnicate'"),
        (&["-x"], "Unrecognized option: 'x'"),
        (
            &["--test-threads=0"],
            "argument for --test-threads must not be 0",
        ),
        (
            &["--test-threads=many"],
            "argument for --test-threads must be a number > 0",
        ),
        (
            &["--color=sometimes"],
            "argument for --color must be auto, always, or never",
        ),
        (&["--format=json"], "--format json is not implemented"),
        (&["-Z", "nightly-only"], "unknown -Z option: 'nightly-only'"),
        (&["--skip"], "Argument to option 'skip' missing"),
        (&["--list=yes"], "Option 'list' does not take an argument"),
    ];
    for (args, message) in refusals {
        let error = Arguments::parse(args.iter().copied()).expect_err("refused");
        assert!(error.to_string().starts_with(message), "{args:?}: {error}");
    }
    for accepted in [
        &["--test-threads=1"][..],
        &["--color=always"],
        &["--format=pretty"],
        &["-Z", "unstable-options"],
        &["--skip", "x"],
        &["--list"],
    ] {
        Arguments::parse(accepted.iter().copied()).expect("the valid neighbour parses");
    }
}

thin_rust_testkit::harness_main!(
    the_parser_accepts_the_libtest_flag_set,
    the_parser_refuses_what_libtest_refuses_and_accepts_the_neighbours,
);
