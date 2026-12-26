// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The two variables of a property run, read by this binary as its own child.

#![forbid(unsafe_code)]
#![expect(clippy::print_stdout, reason = "a case tests what it prints")]

use std::process::Command;

use thin_rust_testkit::prop::{self, CASES_VARIABLE, Config, Runner, SEED_VARIABLE, seed_for};

/// Run by [`the_seed_variable_overrides_the_default_seed`] as a child process:
/// prints the seed a runner picks for a fixed name.
#[test]
fn print_the_runner_seed() {
    println!(
        "runner seed = {:#x}",
        Runner::new(Config::default(), "seed_probe").seed()
    );
}

#[test]
fn the_seed_variable_overrides_the_default_seed() {
    let run = |seed: Option<&str>| {
        let mut command = Command::new(std::env::current_exe().expect("the test binary"));
        command.args([
            "--exact",
            "print_the_runner_seed",
            "--nocapture",
            "--test-threads=1",
        ]);
        match seed {
            Some(seed) => command.env(SEED_VARIABLE, seed),
            None => command.env_remove(SEED_VARIABLE),
        };
        let output = command.output().expect("run the test binary");
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    };
    let (ok, stdout) = run(None);
    assert!(ok, "{stdout}");
    assert!(
        stdout.contains(&format!("runner seed = {:#x}", seed_for("seed_probe"))),
        "{stdout}"
    );
    let (ok, stdout) = run(Some("0x1234"));
    assert!(ok, "{stdout}");
    assert!(stdout.contains("runner seed = 0x1234"), "{stdout}");
    let (ok, _) = run(Some("not-a-seed"));
    assert!(!ok, "an unparseable seed is refused rather than ignored");
}

/// Run by [`the_cases_variable_sets_the_count_and_refuses_garbage`] as a child
/// process: prints the case count a property offering a deeper search picks.
#[test]
fn print_the_case_count() {
    println!("case count = {}", prop::cases_from_env(7));
}

#[test]
fn the_cases_variable_sets_the_count_and_refuses_garbage() {
    let run = |cases: Option<&str>| {
        let mut command = Command::new(std::env::current_exe().expect("the test binary"));
        command.args([
            "--exact",
            "print_the_case_count",
            "--nocapture",
            "--test-threads=1",
        ]);
        match cases {
            Some(cases) => command.env(CASES_VARIABLE, cases),
            None => command.env_remove(CASES_VARIABLE),
        };
        let output = command.output().expect("run the test binary");
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    };
    let (ok, stdout) = run(None);
    assert!(ok && stdout.contains("case count = 7"), "{stdout}");
    let (ok, stdout) = run(Some("12"));
    assert!(ok && stdout.contains("case count = 12"), "{stdout}");
    for refused in ["0", "many", "-3"] {
        let (ok, _) = run(Some(refused));
        assert!(!ok, "`{refused}` is refused rather than ignored");
    }
}
