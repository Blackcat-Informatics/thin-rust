// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A libtest-compatible runner for `harness = false` test targets.
//!
//! A target that generates its cases at run time — one per manifest entry, one
//! per corpus file — declares `harness = false` and hands its cases to
//! [`main`]:
//!
//! ```no_run
//! use thin_rust_testkit::harness::{self, Failed, Trial};
//!
//! fn main() -> std::process::ExitCode {
//!     let cases = vec![
//!         Trial::test("arithmetic", || {
//!             if 1 + 1 == 2 { Ok(()) } else { Err(Failed::from("arithmetic broke")) }
//!         }),
//!         Trial::test("slow_case", || Ok(())).with_ignored_flag(true),
//!     ];
//!     harness::main(cases)
//! }
//! ```
//!
//! # What is the same as libtest
//!
//! * **Console output**, line for line: `running N tests`, one
//!   `test <name> ... ok|FAILED|ignored` line per case (or libtest's terse
//!   `.`/`F`/`i` characters, wrapped at 88 with a `done/total` count), the
//!   `failures:` section with a `---- <name> stdout ----` block per failure,
//!   the sorted failure list, and the tally line
//!   `test result: ok|FAILED. P passed; F failed; I ignored; 0 measured; X filtered out; finished in S.SSs`
//!   that Cargo and readers of build logs look for.
//! * **Flags**: name filters (substring, any of several), `--exact`,
//!   `--skip` (repeatable), `--list`, `--format pretty|terse`, `-q`/`--quiet`,
//!   `--ignored`, `--include-ignored`, `--nocapture` (and its newer spelling
//!   `--no-capture`), `--show-output`, `--color auto|always|never`,
//!   `--test-threads N`, `-Z unstable-options`, and `-h`/`--help`; plus the
//!   `RUST_TEST_THREADS` and `RUST_TEST_NOCAPTURE` environment variables.
//!   Every other flag is refused with libtest's message and exit status 101 —
//!   a flag this runner does not implement is never silently ignored.
//! * **Isolation**: each case runs under `catch_unwind`, so a panicking case
//!   is `FAILED` with its panic message and every other case still runs.
//! * **Parallelism**: cases run on `--test-threads` worker threads (default:
//!   the available parallelism); with one thread each case's
//!   `test <name> ... ` is printed before it starts, as libtest does.
//! * **Exit status**: 0 when nothing failed, 101 otherwise.
//!
//! # What differs, and why
//!
//! * **Order**: cases run and list in the order given, not sorted by name.
//!   A generated suite's order is part of its contract (a directory walk's
//!   order, for instance), and the caller can sort if it wants libtest's.
//! * **Captured output**: libtest captures a case's standard output through an
//!   interface that is not stable Rust. Here a case's own prints go straight
//!   to the process's output; only its panic message is captured, and shown
//!   in the `failures:` section (or immediately, under `--nocapture`).
//! * **Names are unique**: two cases with one name are refused before
//!   anything runs, since a filter or a failure report naming one of them
//!   would be ambiguous.
//! * **Console locking**: the standard output lock is taken per write, never
//!   for the whole run, so a case that prints from a worker thread or from a
//!   thread it spawned does not block behind the reporter.
//!
//! # On `wasm32-unknown-unknown`
//!
//! The same target runs in Node.js under `tools/wasm-test-runner.mjs` of the
//! repository, set as the Cargo runner. The standard library has no command
//! line, environment, console or clock there, so the harness takes all four
//! from the runner's host, and the output is the same console lines and tally.
//!
//! * Cases run serially: there are no threads. `--test-threads` is accepted
//!   and has no effect.
//! * A panic aborts a `wasm32` module (the module traps; nothing unwinds), so a
//!   panicking case ends the run. It is still reported `FAILED` with its
//!   message, followed by the `failures:` section, a note giving the number of
//!   cases that did not run, and the tally. The runner then exits 101. A
//!   JavaScript exception that escapes a case, such as a read of a host clock
//!   that [`without_host_clock_or_entropy`] withdrew, is reported the same
//!   way with the exception's text. Because the run ends there, the message
//!   is shown in the `failures:` section even under `--nocapture`.
//! * The exit status is reported to the host by [`main`]. A module that
//!   returns without reporting one is refused by the runner.
//!
//! A `harness = false` target written as plain functions uses
//! [`harness_main!`](crate::harness_main) instead of writing `main` itself.

use std::any::Any;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt::{self, Write as _};
use std::io::{self, Write};
use std::panic::{self, AssertUnwindSafe};
use std::process::ExitCode;
use std::sync::mpsc;
use std::sync::{Mutex, Once};

#[cfg(target_arch = "wasm32")]
use crate::host;

/// The exit status of a failed run or a refused command line, as libtest's.
pub const ERROR_EXIT_CODE: u8 = 101;

/// libtest's terse-format line width.
const TERSE_COLUMNS: usize = 88;

/// A case's failure, with the message shown in the `failures:` section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    message: Option<String>,
}

impl Failed {
    /// A failure with no message.
    #[must_use]
    pub const fn without_message() -> Self {
        Self { message: None }
    }

    /// The failure's message, if any.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }
}

impl<M: fmt::Display> From<M> for Failed {
    fn from(message: M) -> Self {
        Self {
            message: Some(message.to_string()),
        }
    }
}

type Name = Cow<'static, str>;

enum Body {
    Static(fn() -> Result<(), Failed>),
    Dynamic(Box<dyn FnOnce() -> Result<(), Failed> + Send + 'static>),
}

/// One named case.
pub struct Trial {
    name: Name,
    ignored: bool,
    body: Body,
}

thin_rust_error::debug_non_exhaustive!(Trial { name, ignored });

impl Trial {
    /// A case named `name` that runs `body`. A panic in `body` fails the case.
    pub fn test<F>(name: impl Into<String>, body: F) -> Self
    where
        F: FnOnce() -> Result<(), Failed> + Send + 'static,
    {
        Self {
            name: Cow::Owned(name.into()),
            ignored: false,
            body: Body::Dynamic(Box::new(body)),
        }
    }

    /// A case with a static name and a function that captures no state.
    /// Registration borrows the name. A panic or a returned error fails the case.
    #[must_use]
    pub const fn static_test(name: &'static str, body: fn() -> Result<(), Failed>) -> Self {
        Self {
            name: Cow::Borrowed(name),
            ignored: false,
            body: Body::Static(body),
        }
    }

    /// Mark the case ignored (`#[ignore]`): skipped unless `--ignored` or
    /// `--include-ignored` is given.
    #[must_use]
    pub fn with_ignored_flag(mut self, ignored: bool) -> Self {
        self.ignored = ignored;
        self
    }

    /// The case's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the case is marked ignored.
    #[must_use]
    pub const fn is_ignored(&self) -> bool {
        self.ignored
    }
}

/// libtest's console formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// One `test <name> ... <result>` line per case.
    Pretty,
    /// One character per case.
    Terse,
}

/// libtest's `--color` choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorChoice {
    /// Colour when standard output is a terminal.
    Auto,
    /// Always colour.
    Always,
    /// Never colour.
    Never,
}

/// What the invocation asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Run the selected cases (the default).
    Run,
    /// `--list`: print the selected cases' names instead of running them.
    List,
    /// `-h` / `--help`: print [`USAGE`]; takes precedence over `--list`.
    Help,
}

/// Which cases run with respect to their ignored flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunIgnored {
    /// Ignored cases are reported `ignored` (the default).
    No,
    /// Only ignored cases run (`--ignored`).
    Only,
    /// Every case runs (`--include-ignored`).
    Yes,
}

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    /// Name filters; a case runs when its name contains any of them (or
    /// equals one, under `--exact`). Empty means every case.
    pub filters: Vec<String>,
    /// `--exact`.
    pub exact: bool,
    /// `--skip` filters, with the same matching rule as `filters`.
    pub skip: Vec<String>,
    /// `--list`, `--help`, or neither.
    pub action: Action,
    /// `--format` / `-q`.
    pub format: Format,
    /// `--ignored` / `--include-ignored`.
    pub run_ignored: RunIgnored,
    /// `--nocapture` or `RUST_TEST_NOCAPTURE`.
    pub nocapture: bool,
    /// `--show-output`.
    pub show_output: bool,
    /// `--color`.
    pub color: ColorChoice,
    /// `--test-threads` or `RUST_TEST_THREADS`; `None` means the available
    /// parallelism.
    pub test_threads: Option<usize>,
}

impl Default for Arguments {
    fn default() -> Self {
        Self {
            filters: Vec::new(),
            exact: false,
            skip: Vec::new(),
            action: Action::Run,
            format: Format::Pretty,
            run_ignored: RunIgnored::No,
            nocapture: false,
            show_output: false,
            color: ColorChoice::Auto,
            test_threads: None,
        }
    }
}

/// A refused command line. Its `Display` is libtest's message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgumentError(String);

impl fmt::Display for ArgumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ArgumentError {}

/// The usage text `--help` prints.
pub const USAGE: &str = "\
Usage: <test binary> [OPTIONS] [FILTERS...]

Options:
        --include-ignored
                        Run ignored and not ignored tests
        --ignored       Run only ignored tests
        --test-threads n_threads
                        Number of threads used for running tests in parallel
        --skip FILTER   Skip tests whose names contain FILTER (this flag can
                        be used multiple times)
        --exact         Exactly match filters rather than by substring
        --list          List all tests
    -q, --quiet         Display one character per test instead of one line.
                        Alias to --format=terse
        --nocapture     Show a failing test's panic message as it happens
                        (alias: --no-capture)
        --show-output   Show the successes section
        --color auto|always|never
                        Configure coloring of output
        --format pretty|terse
                        Configure formatting of output
    -Z unstable-options Accepted for libtest compatibility
    -h, --help          Display this message
";

impl Arguments {
    /// Parse the process's arguments (after the program name) and the
    /// `RUST_TEST_THREADS` / `RUST_TEST_NOCAPTURE` environment variables.
    ///
    /// On `wasm32` both come from the runner's host: Node's command line after
    /// the module path, and Node's environment.
    ///
    /// # Errors
    ///
    /// Those of [`Self::parse`], and a `RUST_TEST_THREADS` that is not a
    /// positive integer.
    pub fn from_env() -> Result<Self, ArgumentError> {
        let mut arguments = Self::parse(platform::args())?;
        if !arguments.nocapture {
            arguments.nocapture =
                platform::env_var("RUST_TEST_NOCAPTURE").is_some_and(|value| value != "0");
        }
        if arguments.test_threads.is_none()
            && let Some(value) = platform::env_var("RUST_TEST_THREADS")
        {
            arguments.test_threads = Some(parse_threads(&value).map_err(|_error| {
                ArgumentError(format!(
                    "RUST_TEST_THREADS is `{value}`, should be a positive integer."
                ))
            })?);
        }
        Ok(arguments)
    }

    /// Parse `args` (without the program name), ignoring the environment.
    ///
    /// # Errors
    ///
    /// An option that this runner does not implement, a value for an option
    /// that takes none, a missing or malformed value, and options that exclude
    /// each other. A repeated option is no error: `--skip` adds a name, any
    /// other option with a value takes the last one, and a flag counts once.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm for each option, in the order of the usage text"
    )]
    pub fn parse<I, S>(args: I) -> Result<Self, ArgumentError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut parsed = Self::default();
        let mut list = false;
        let mut help = false;
        let mut include_ignored = false;
        let mut only_ignored = false;
        let mut format: Option<String> = None;
        let mut quiet = false;
        let mut color: Option<String> = None;
        let mut threads: Option<String> = None;
        let mut rest = args
            .into_iter()
            .map(Into::into)
            .collect::<VecDeque<String>>();
        while let Some(argument) = rest.pop_front() {
            if argument == "--" {
                parsed.filters.extend(rest);
                break;
            }
            if let Some(long) = argument.strip_prefix("--") {
                let (name, inline) = match long.split_once('=') {
                    Some((name, value)) => (name, Some(value.to_owned())),
                    None => (long, None),
                };
                let flag = |set: &mut bool| {
                    if inline.is_some() {
                        return Err(ArgumentError(format!(
                            "Option '{name}' does not take an argument"
                        )));
                    }
                    *set = true;
                    Ok(())
                };
                match name {
                    "exact" => flag(&mut parsed.exact)?,
                    "list" => flag(&mut list)?,
                    "ignored" => flag(&mut only_ignored)?,
                    "include-ignored" => flag(&mut include_ignored)?,
                    "nocapture" | "no-capture" => flag(&mut parsed.nocapture)?,
                    "show-output" => flag(&mut parsed.show_output)?,
                    "quiet" => flag(&mut quiet)?,
                    "help" => flag(&mut help)?,
                    "skip" => parsed.skip.push(value_of(name, inline, &mut rest)?),
                    "format" => format = Some(value_of(name, inline, &mut rest)?),
                    "color" => color = Some(value_of(name, inline, &mut rest)?),
                    "test-threads" => threads = Some(value_of(name, inline, &mut rest)?),
                    _ => {
                        return Err(ArgumentError(format!("Unrecognized option: '{name}'")));
                    }
                }
            } else if let Some(short) = argument.strip_prefix('-').filter(|s| !s.is_empty()) {
                match short {
                    "q" => quiet = true,
                    "h" => help = true,
                    "Z" => unstable(&value_of("Z", None, &mut rest)?)?,
                    _ => {
                        if let Some(option) = short.strip_prefix('Z') {
                            unstable(option)?;
                            continue;
                        }
                        let first = short.chars().next().unwrap_or('-');
                        return Err(ArgumentError(format!("Unrecognized option: '{first}'")));
                    }
                }
            } else {
                parsed.filters.push(argument);
            }
        }

        parsed.action = if help {
            Action::Help
        } else if list {
            Action::List
        } else {
            Action::Run
        };
        if include_ignored && only_ignored {
            return Err(ArgumentError(
                "the options --include-ignored and --ignored are mutually exclusive".to_owned(),
            ));
        }
        parsed.run_ignored = if include_ignored {
            RunIgnored::Yes
        } else if only_ignored {
            RunIgnored::Only
        } else {
            RunIgnored::No
        };
        parsed.format = match (format.as_deref(), quiet) {
            (None | Some("pretty"), false) => Format::Pretty,
            (None | Some("terse"), true) | (Some("terse"), false) => Format::Terse,
            (Some("pretty"), true) => {
                return Err(ArgumentError(
                    "the options --format=pretty and -q/--quiet are mutually exclusive".to_owned(),
                ));
            }
            (Some(unsupported @ ("json" | "junit")), _) => {
                return Err(ArgumentError(format!(
                    "--format {unsupported} is not implemented by this harness \
                     (expected pretty or terse)"
                )));
            }
            (Some(other), _) => {
                return Err(ArgumentError(format!(
                    "argument for --format must be pretty, terse, json or junit (was {other})"
                )));
            }
        };
        parsed.color = match color.as_deref() {
            None | Some("auto") => ColorChoice::Auto,
            Some("always") => ColorChoice::Always,
            Some("never") => ColorChoice::Never,
            Some(other) => {
                return Err(ArgumentError(format!(
                    "argument for --color must be auto, always, or never (was {other})"
                )));
            }
        };
        if let Some(threads) = threads {
            parsed.test_threads = Some(parse_threads(&threads).map_err(|reason| {
                ArgumentError(format!("argument for --test-threads {reason}"))
            })?);
        }
        Ok(parsed)
    }
}

/// The value of an option taking one: inline after `=`, or the next argument.
fn value_of(
    name: &str,
    inline: Option<String>,
    rest: &mut VecDeque<String>,
) -> Result<String, ArgumentError> {
    inline
        .or_else(|| rest.pop_front())
        .ok_or_else(|| ArgumentError(format!("Argument to option '{name}' missing")))
}

/// `-Z <option>`: only `unstable-options` exists.
fn unstable(option: &str) -> Result<(), ArgumentError> {
    if option == "unstable-options" {
        Ok(())
    } else {
        Err(ArgumentError(format!("unknown -Z option: '{option}'")))
    }
}

/// A positive thread count.
fn parse_threads(value: &str) -> Result<usize, String> {
    match value.parse::<usize>() {
        Ok(0) => Err("must not be 0".to_owned()),
        Ok(threads) => Ok(threads),
        Err(error) => Err(format!("must be a number > 0 (error: {error})")),
    }
}

/// What a run produced. `measured` is always 0: this runner has no benches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Conclusion {
    /// Cases that passed.
    pub passed: usize,
    /// Cases that failed.
    pub failed: usize,
    /// Cases reported `ignored`.
    pub ignored: usize,
    /// Cases removed by filters, `--skip` or `--ignored`.
    pub filtered_out: usize,
}

impl Conclusion {
    /// Whether any case failed.
    #[must_use]
    pub const fn has_failed(&self) -> bool {
        self.failed > 0
    }

    /// 0, or 101 when a case failed.
    pub fn exit_code(&self) -> ExitCode {
        if self.has_failed() {
            ExitCode::from(ERROR_EXIT_CODE)
        } else {
            ExitCode::SUCCESS
        }
    }
}

/// Parse the command line, run `trials`, print libtest's output to standard
/// output, and return the exit status. A refused command line prints
/// `error: <message>` to standard error and returns 101.
///
/// On `wasm32` the status is also reported to the runner's host, which is where
/// the runner reads it; see the documentation of this module.
///
/// `THIN_RUST_TEST_REQUIRE_EXACT=1` requires a nonempty exact selection and refuses
/// a run unless every requested filter executes one case. Unset or `0` keeps
/// libtest's behavior, and any other value is refused.
pub fn main(trials: impl IntoIterator<Item = Trial>) -> ExitCode {
    finish_main(trials, false)
}

/// Run cases and reporting synchronously on the calling thread.
///
/// Whole-process allocation measurements require the runner to stay outside
/// each case's measurement window. Requests for multiple test threads, through
/// either the command line or `RUST_TEST_THREADS`, are refused. Threads spawned
/// by the case itself, including pool workers, remain available.
pub fn serial_main(trials: impl IntoIterator<Item = Trial>) -> ExitCode {
    finish_main(trials, true)
}

fn finish_main(trials: impl IntoIterator<Item = Trial>, serial: bool) -> ExitCode {
    let status = main_status(trials, serial);
    platform::report_exit(status);
    ExitCode::from(status)
}

/// [`main`]'s status as a number, so that it can be reported before it
/// becomes an opaque [`ExitCode`].
fn main_status(trials: impl IntoIterator<Item = Trial>, serial: bool) -> u8 {
    let mut arguments = match Arguments::from_env() {
        Ok(arguments) => arguments,
        Err(error) => {
            platform::print_error(&format!("error: {error}\n"));
            return ERROR_EXIT_CODE;
        }
    };
    if serial && arguments.action == Action::Run {
        if arguments.test_threads.is_some_and(|threads| threads > 1) {
            platform::print_error(
                "error: whole-process measurements require --test-threads=1; concurrent test execution would contaminate the measurement (also check RUST_TEST_THREADS)\n",
            );
            return ERROR_EXIT_CODE;
        }
        arguments.test_threads = Some(1);
    }
    let expected = match platform::env_var("THIN_RUST_TEST_REQUIRE_EXACT").as_deref() {
        None | Some("0") => None,
        Some("1")
            if arguments.action == Action::Run
                && arguments.exact
                && !arguments.filters.is_empty() =>
        {
            Some(arguments.filters.len())
        }
        Some("1") => {
            platform::print_error(
                "error: THIN_RUST_TEST_REQUIRE_EXACT requires --exact and nonempty filters to run\n",
            );
            return ERROR_EXIT_CODE;
        }
        Some(value) => {
            platform::print_error(&format!(
                "error: THIN_RUST_TEST_REQUIRE_EXACT is `{value}`, expected 0 or 1\n"
            ));
            return ERROR_EXIT_CODE;
        }
    };
    if arguments.action == Action::Help {
        let mut out = Console::new();
        return match out.write_all(USAGE.as_bytes()).and_then(|()| out.flush()) {
            Ok(()) => 0,
            Err(error) => {
                platform::print_error(&format!("error: {error}\n"));
                ERROR_EXIT_CODE
            }
        };
    }
    let trials: Vec<Trial> = trials.into_iter().collect();
    let color = match arguments.color {
        ColorChoice::Always => true,
        ColorChoice::Never => false,
        ColorChoice::Auto => platform::stdout_is_terminal(),
    };
    let mut out = Console::new();
    match run_to(&arguments, trials, &mut out, color) {
        Ok(conclusion) if conclusion.has_failed() => ERROR_EXIT_CODE,
        Ok(conclusion) => {
            let executed = conclusion.passed + conclusion.failed;
            if let Some(expected) = expected
                && executed != expected
            {
                platform::print_error(&format!(
                    "error: required {expected} exact cases to execute, but {executed} executed\n"
                ));
                return ERROR_EXIT_CODE;
            }
            0
        }
        Err(error) => {
            platform::print_error(&format!("error: {error}\n"));
            ERROR_EXIT_CODE
        }
    }
}

/// Write `line` and a newline to standard output as one write.
///
/// Natively this goes straight to the process's standard output, bypassing
/// the `print!` capture libtest installs, so the line reaches the console
/// under a plain `cargo test` without `--nocapture` as well as under this
/// runner. On `wasm32` it goes to the runner's host console, where `println!`
/// reaches nothing. Panics if standard output cannot be written, as
/// `println!` does.
pub fn print_line(line: &str) {
    let mut text = String::with_capacity(line.len() + 1);
    text.push_str(line);
    text.push('\n');
    platform::print_raw(&text);
}

/// A determinism digest: `compute` run with every host clock and entropy source
/// withdrawn ([`without_host_clock_or_entropy`]), reported on one
/// `determinism-digest case=<case> digest=<16 hex digits> corpus_len=<n>` line
/// ([`print_line`]) for the cross-target determinism scripts to compare, and
/// returned. `corpus_len` is the size of the corpus the digest covers.
pub fn report_digest(case: &str, corpus_len: usize, compute: impl FnOnce() -> u64) -> u64 {
    let value = without_host_clock_or_entropy(compute);
    print_line(&format!(
        "determinism-digest case={case} digest={value:016x} corpus_len={corpus_len}"
    ));
    value
}

/// [`report_digest`] of `transcript`'s FNV-1a digest, held to `golden`: the one
/// check a cross-target determinism case makes of the transcript it pins, so a native
/// and a `wasm32` run of the same case agree byte for byte or fail naming both digests.
///
/// # Panics
///
/// When the digest is not `golden`, with the transcript itself when it is short
/// enough to read.
pub fn assert_transcript_digest(case: &str, transcript: &str, golden: u64) {
    let digest = report_digest(case, transcript.len(), || {
        thin_rust_fnv::fnv1a64(transcript.as_bytes())
    });
    let shown = if transcript.len() <= 16 * 1024 {
        transcript
    } else {
        "(too long to show)"
    };
    assert_eq!(
        digest,
        golden,
        "{case}: transcript digest {digest:016x} over {} bytes:\n{shown}",
        transcript.len()
    );
}

/// Run `computation` with every host clock and entropy source withdrawn, and
/// return its value.
///
/// On `wasm32` each of the host's clocks (`Date`, `performance.now`,
/// `process.hrtime`, `process.uptime`) and entropy sources (`Math.random`,
/// Web Crypto's `getRandomValues` and `randomUUID`, and `node:crypto`'s random
/// functions) throws an error that names it for the duration. A computation
/// that reaches one fails its case by that source's name, rather than
/// producing an answer that agrees across targets by accident. Seals nest.
///
/// Natively there is no host to withdraw, and `computation` simply runs. The
/// `wasm32` run of the same case is the one that observes the seal.
pub fn without_host_clock_or_entropy<T>(computation: impl FnOnce() -> T) -> T {
    #[cfg(target_arch = "wasm32")]
    {
        host::seal();
        let value = computation();
        host::unseal();
        value
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        computation()
    }
}

/// Run `trials` under `arguments`, writing libtest's console output to `out`
/// (uncoloured). Returns what the run concluded, or an error when the output
/// could not be written or two cases share a name.
///
/// On `wasm32` a panicking case ends the module, and its report goes to the
/// runner's host console rather than to `out`.
///
/// # Errors
///
/// Two cases with one name, a failed write to `out`, and a worker thread that
/// does not start.
pub fn run(
    arguments: &Arguments,
    trials: Vec<Trial>,
    out: &mut dyn Write,
) -> io::Result<Conclusion> {
    run_to(arguments, trials, out, false)
}

fn run_to(
    arguments: &Arguments,
    trials: Vec<Trial>,
    out: &mut dyn Write,
    color: bool,
) -> io::Result<Conclusion> {
    check_names(&trials)?;
    let total = trials.len();
    let mut selected = trials;
    selected.retain(|trial| is_selected(arguments, trial));
    let filtered_out = total - selected.len();

    if arguments.action == Action::List {
        write_list(&selected, arguments.format, out)?;
        return Ok(Conclusion {
            filtered_out,
            ..Conclusion::default()
        });
    }

    let started = platform::Stopwatch::start();
    let noun = if selected.len() == 1 { "test" } else { "tests" };
    out.write_all(format!("\nrunning {} {noun}\n", selected.len()).as_bytes())?;
    out.flush()?;

    let threads = platform::threads(arguments.test_threads);
    let mut report = Report {
        format: arguments.format,
        color,
        serial: threads == 1,
        show_output: arguments.show_output,
        #[cfg(target_arch = "wasm32")]
        sections: crate::host::start_sections(),
        total: selected.len(),
        done: 0,
        conclusion: Conclusion {
            filtered_out,
            ..Conclusion::default()
        },
        failures: Vec::new(),
        successes: Vec::new(),
        buffer: String::with_capacity(512),
    };

    install_panic_hook();
    let runs = |trial: &Trial| !trial.ignored || arguments.run_ignored != RunIgnored::No;
    let running = selected.iter().filter(|trial| runs(trial)).count();
    if threads == 1 || running <= 1 {
        let count = selected.len();
        for (index, trial) in selected.into_iter().enumerate() {
            if runs(&trial) {
                report.start(out, &trial.name)?;
                let armed = platform::arm(&mut report, &trial.name, count - index - 1, &started);
                let (name, outcome) = execute(trial, arguments.nocapture);
                if armed {
                    platform::disarm();
                }
                report.finish(out, name, outcome)?;
            } else {
                report.finish(out, trial.name, Outcome::Ignored)?;
            }
        }
    } else {
        let mut queue = VecDeque::with_capacity(running);
        for trial in selected {
            if runs(&trial) {
                queue.push_back(trial);
            } else {
                report.finish(out, trial.name, Outcome::Ignored)?;
            }
        }
        let threads = threads.min(running);
        run_parallel(queue, threads, arguments.nocapture, &mut report, out)?;
    }

    let elapsed = format!("{:.2}", started.seconds());
    report.summary(&elapsed, None, 0);
    out.write_all(report.buffer.as_bytes())?;
    out.flush()?;
    Ok(report.conclusion)
}

/// Refuse two cases that share a name.
fn check_names(trials: &[Trial]) -> io::Result<()> {
    if trials.is_sorted_by(|left, right| left.name < right.name) {
        return Ok(());
    }
    // Sorting indices keeps registration order intact. The second index
    // of each equal pair is a repeated registration. Report the earliest.
    let mut indices: Vec<_> = (0..trials.len()).collect();
    indices.sort_unstable_by_key(|&index| (trials[index].name(), index));
    if let Some(index) = indices
        .windows(2)
        .filter(|pair| trials[pair[0]].name == trials[pair[1]].name)
        .map(|pair| pair[1])
        .min()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "two cases are named `{}`; case names must be unique",
                trials[index].name
            ),
        ));
    }
    Ok(())
}

/// Write the answer to `--list`.
fn write_list(selected: &[Trial], format: Format, out: &mut dyn Write) -> io::Result<()> {
    for trial in selected {
        writeln!(out, "{}: test", trial.name)?;
    }
    if format == Format::Pretty {
        if !selected.is_empty() {
            writeln!(out)?;
        }
        let noun = if selected.len() == 1 { "test" } else { "tests" };
        writeln!(out, "{} {noun}, 0 benchmarks", selected.len())?;
    }
    out.flush()
}

/// Run the cases of `queue` on `threads` workers and report each as it ends.
fn run_parallel(
    queue: VecDeque<Trial>,
    threads: usize,
    nocapture: bool,
    report: &mut Report,
    out: &mut dyn Write,
) -> io::Result<()> {
    let queue = Mutex::new(queue);
    let (sender, receiver) = mpsc::sync_channel::<(Name, Outcome)>(threads);
    std::thread::scope(|scope| -> io::Result<()> {
        for index in 0..threads {
            let sender = sender.clone();
            let queue = &queue;
            std::thread::Builder::new()
                .name(format!("thin-rust-testkit-worker-{index}"))
                .spawn_scoped(scope, move || {
                    loop {
                        let next = queue
                            .lock()
                            .expect("the case queue is never poisoned: cases run outside the lock")
                            .pop_front();
                        let Some(trial) = next else { break };
                        if sender.send(execute(trial, nocapture)).is_err() {
                            break;
                        }
                    }
                })?;
        }
        drop(sender);
        for (name, outcome) in receiver {
            report.finish(out, name, outcome)?;
        }
        Ok(())
    })
}

/// Whether `trial` survives the name filters, `--skip` and `--ignored`.
fn is_selected(arguments: &Arguments, trial: &Trial) -> bool {
    let matches = |pattern: &String| {
        if arguments.exact {
            trial.name == *pattern
        } else {
            trial.name.contains(pattern.as_str())
        }
    };
    (arguments.filters.is_empty() || arguments.filters.iter().any(matches))
        && !arguments.skip.iter().any(matches)
        && (arguments.run_ignored != RunIgnored::Only || trial.ignored)
}

/// How one case ended.
#[derive(Debug)]
enum Outcome {
    Passed,
    Failed(String),
    Ignored,
}

thread_local! {
    /// The panic message of the case running on this thread, while one runs.
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

struct Capture {
    name: Name,
    message: String,
    echo: bool,
}

/// Route panics on a thread running a case into that case's capture; every
/// other panic goes to the hook that was installed before.
///
/// On `wasm32` the panic ends the module, so a case's panic is handed to the
/// host's armed report at once, and any other panic's message is written to
/// the host's standard error (the standard library's hook has no console
/// there).
#[expect(
    clippy::print_stderr,
    reason = "an uncaptured case writes where the standard hook would"
)]
fn install_panic_hook() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let location = info
                .location()
                .map_or_else(String::new, |location| format!(" at {location}"));
            let payload = panic_message(info.payload()).unwrap_or("Box<dyn Any>");
            let handled = CAPTURE.with(|slot| {
                let Ok(mut slot) = slot.try_borrow_mut() else {
                    return false;
                };
                let Some(capture) = slot.as_mut() else {
                    return false;
                };
                #[cfg_attr(
                    not(target_arch = "wasm32"),
                    expect(unused_mut, reason = "only the other target adds to it")
                )]
                let mut text =
                    format!("thread '{}' panicked{location}:\n{payload}\n", capture.name);
                // The panic is final here, so the property that runs can never
                // report its seed itself.
                #[cfg(target_arch = "wasm32")]
                text.push_str(&crate::prop::interrupted());
                if cfg!(target_arch = "wasm32") {
                    platform::fail_armed(&text);
                } else if capture.echo {
                    eprint!("{text}");
                }
                if capture.message.is_empty() {
                    capture.message = text;
                } else {
                    capture.message.push_str(&text);
                }
                true
            });
            if !handled {
                if cfg!(target_arch = "wasm32") {
                    platform::print_error(&format!(
                        "thread 'main' panicked{location}:\n{payload}\n"
                    ));
                }
                previous(info);
            }
        }));
    });
}

/// The message a panic carried: its `&str` or `String` payload, the two types
/// `panic!` produces; `None` for any other payload. Every runner here that
/// reports a caught panic reads it through this one function.
pub(crate) fn panic_message(payload: &(dyn Any + Send)) -> Option<&str> {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
}

/// Run one case body under `catch_unwind`, capturing its panic message.
fn execute(trial: Trial, echo: bool) -> (Name, Outcome) {
    // The panic hook needs ownership of a dynamic name while the case runs.
    // Restore an outer capture if the case itself ran a suite on this thread.
    let previous = CAPTURE.replace(Some(Capture {
        name: trial.name,
        message: String::new(),
        echo,
    }));
    let result = panic::catch_unwind(AssertUnwindSafe(|| match trial.body {
        Body::Static(body) => body(),
        Body::Dynamic(body) => body(),
    }));
    let captured = CAPTURE
        .replace(previous)
        .expect("the running case owns its capture");
    let outcome = match result {
        Ok(Ok(())) => Outcome::Passed,
        Ok(Err(failed)) => Outcome::Failed(failed.message.unwrap_or_default()),
        Err(_) if echo => Outcome::Failed(String::new()),
        Err(_) => Outcome::Failed(captured.message),
    };
    (captured.name, outcome)
}

/// A single output buffer serves the case line, the tally and the report
/// handed to the WebAssembly host before each case starts.
struct Report {
    #[cfg(target_arch = "wasm32")]
    sections: Option<crate::host::Sections>,
    format: Format,
    color: bool,
    serial: bool,
    show_output: bool,
    total: usize,
    done: usize,
    conclusion: Conclusion,
    failures: Vec<(Name, String)>,
    successes: Vec<Name>,
    buffer: String,
}

impl Report {
    /// Before a case runs, serial pretty output names it first, as libtest.
    fn start(&mut self, out: &mut dyn Write, name: &str) -> io::Result<()> {
        if self.format == Format::Pretty && self.serial {
            self.buffer.clear();
            let _ = write!(self.buffer, "test {name} ... ");
            out.write_all(self.buffer.as_bytes())?;
            out.flush()?;
        }
        Ok(())
    }

    /// After a case ends, write its result as one piece.
    fn finish(&mut self, out: &mut dyn Write, name: Name, outcome: Outcome) -> io::Result<()> {
        if self.format == Format::Terse && !self.color && !self.wraps() {
            out.write_all(outcome.words().1.as_bytes())?;
        } else {
            self.line(&name, &outcome);
            out.write_all(self.buffer.as_bytes())?;
        }
        out.flush()?;
        self.done += 1;
        match outcome {
            Outcome::Passed => {
                self.conclusion.passed += 1;
                if self.show_output {
                    #[cfg(target_arch = "wasm32")]
                    if self.sections.is_some() {
                        crate::host::arm(&name, crate::host::PASS, 0.0);
                    }
                    self.successes.push(name);
                }
            }
            Outcome::Failed(message) => {
                self.conclusion.failed += 1;
                #[cfg(target_arch = "wasm32")]
                if self.sections.is_some() {
                    self.buffer.clear();
                    self.buffer.push_str(crate::host::FAIL);
                    self.buffer.push_str(&message);
                    crate::host::arm(&name, &self.buffer, 0.0);
                }
                self.failures.push((name, message));
            }
            Outcome::Ignored => self.conclusion.ignored += 1,
        }
        Ok(())
    }

    fn wraps(&self) -> bool {
        self.done % TERSE_COLUMNS == TERSE_COLUMNS - 1
    }

    fn line(&mut self, name: &str, outcome: &Outcome) {
        let (word, short, colour) = outcome.words();
        self.buffer.clear();
        match self.format {
            Format::Pretty => {
                if !self.serial || matches!(outcome, Outcome::Ignored) {
                    let _ = write!(self.buffer, "test {name} ... ");
                }
                self.paint(word, colour);
                self.buffer.push('\n');
            }
            Format::Terse => {
                self.paint(short, colour);
                if self.wraps() {
                    let _ = writeln!(self.buffer, " {}/{}", self.done + 1, self.total);
                }
            }
        }
    }

    fn paint(&mut self, word: &str, colour: &str) {
        if self.color {
            let _ = write!(self.buffer, "\u{1b}[{colour}m{word}\u{1b}[0m");
        } else {
            self.buffer.push_str(word);
        }
    }

    /// Render any earlier failures in execution order and list their names
    /// in sorted order. The armed case appears only in this rendering.
    fn failure_section(&mut self, armed: Option<(&str, &str)>) {
        let text = &mut self.buffer;
        text.push_str("\nfailures:\n");
        let failures = self
            .failures
            .iter()
            .map(|(name, message)| (name.as_ref(), message.as_str()))
            .chain(armed);
        let mut first = true;
        for (name, message) in failures.clone().filter(|(_, message)| !message.is_empty()) {
            if first {
                text.push('\n');
                first = false;
            }
            let _ = write!(text, "---- {name} stdout ----\n{message}\n");
        }
        text.push_str("\nfailures:\n");
        if let Some((name, _)) = armed
            && self.failures.is_empty()
        {
            let _ = writeln!(text, "    {name}");
        } else {
            let mut names: Vec<_> = failures.map(|(name, _)| name).collect();
            names.sort_unstable();
            for name in names {
                let _ = writeln!(text, "    {name}");
            }
        }
    }

    /// Append the tally to a pending abort line or render the final tally.
    /// The host needs a complete report before a trap ends the module.
    fn summary(&mut self, elapsed: &str, armed: Option<(&str, &str)>, not_run: usize) {
        let mut tally = self.conclusion;
        if armed.is_some() {
            tally.failed += 1;
        } else {
            self.buffer.clear();
        }
        self.sections(armed, tally.has_failed());
        if not_run > 0 {
            let noun = if not_run == 1 { "case" } else { "cases" };
            let _ = write!(
                self.buffer,
                "\nnote: {not_run} {noun} not run: a panic ends a wasm32 run at the case that panicked\n"
            );
        }
        self.buffer.push_str("\ntest result: ");
        if tally.has_failed() {
            self.paint("FAILED", "31");
        } else {
            self.paint("ok", "32");
        }
        let Conclusion {
            passed,
            failed,
            ignored,
            filtered_out,
        } = tally;
        let _ = write!(
            self.buffer,
            ". {passed} passed; {failed} failed; {ignored} ignored; 0 measured; \
             {filtered_out} filtered out; finished in {elapsed}s\n\n"
        );
    }

    fn sections(&mut self, armed: Option<(&str, &str)>, failed: bool) {
        #[cfg(target_arch = "wasm32")]
        if self.sections.is_some() && armed.is_some() {
            if self.show_output {
                self.buffer.push_str(crate::host::SUCCESSES);
            }
            self.buffer.push_str(crate::host::FAILURES);
            return;
        }
        if self.show_output {
            self.buffer.push_str("\nsuccesses:\n\nsuccesses:\n");
            self.successes.sort_unstable();
            for name in &self.successes {
                let _ = writeln!(self.buffer, "    {name}");
            }
        }
        if failed {
            self.failure_section(armed);
        }
    }
}

impl Outcome {
    const fn words(&self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Passed => ("ok", ".", "32"),
            Self::Failed(_) => ("FAILED", "F", "31"),
            Self::Ignored => ("ignored", "i", "33"),
        }
    }
}

use platform::Console;

/// The command line, environment, console and clock: the process's natively,
/// the runner's host on `wasm32`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod platform {
    use std::io::{self, IsTerminal as _, Write};
    use std::time::Instant;

    use super::Report;

    /// The arguments after the program name.
    pub(crate) fn args() -> Vec<String> {
        std::env::args().skip(1).collect()
    }

    /// An environment variable, lossily decoded.
    pub(crate) fn env_var(name: &str) -> Option<String> {
        std::env::var_os(name).map(|value| value.to_string_lossy().into_owned())
    }

    /// Write `text` to standard error.
    #[expect(
        clippy::print_stderr,
        reason = "this is the one place that prints an error"
    )]
    pub(crate) fn print_error(text: &str) {
        eprint!("{text}");
    }

    /// Write `text` to standard output under one lock, and flush it.
    #[expect(
        clippy::disallowed_methods,
        reason = "the test runner owns the standard output of its process"
    )]
    pub(crate) fn print_raw(text: &str) {
        let mut out = io::stdout().lock();
        if let Err(error) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
            panic!("failed printing to stdout: {error}");
        }
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the test runner owns the standard output of its process"
    )]
    pub(super) fn stdout_is_terminal() -> bool {
        io::stdout().is_terminal()
    }

    /// The worker count: the request, or the available parallelism.
    pub(super) fn threads(requested: Option<usize>) -> usize {
        requested.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from))
    }

    /// Nothing to report: the process's exit status is `main`'s.
    pub(crate) const fn report_exit(_status: u8) {}

    /// Natively a panicking case unwinds and the run goes on: nothing to arm.
    pub(super) const fn arm(
        _report: &mut Report,
        _name: &str,
        _not_run: usize,
        _started: &Stopwatch,
    ) -> bool {
        false
    }

    pub(super) const fn disarm() {}

    pub(super) const fn fail_armed(_message: &str) {}

    pub(crate) struct Stopwatch(Instant);

    impl Stopwatch {
        pub(crate) fn start() -> Self {
            Self(Instant::now())
        }

        pub(crate) fn seconds(&self) -> f64 {
            self.0.elapsed().as_secs_f64()
        }
    }

    /// Standard output, locked per write rather than per run, so a case
    /// printing from another thread never waits on the reporter.
    pub(super) struct Console;

    impl Console {
        pub(super) const fn new() -> Self {
            Self
        }
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the test runner owns the standard output of its process"
    )]
    impl Write for Console {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            io::stdout().lock().write(buf)
        }

        fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
            io::stdout().lock().write_all(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            io::stdout().lock().flush()
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod platform {
    use std::io::{self, Write};

    use super::{Outcome, Report};
    use crate::host;

    pub(crate) fn args() -> Vec<String> {
        host::args()
    }

    pub(crate) fn env_var(name: &str) -> Option<String> {
        host::env_var(name)
    }

    pub(crate) fn print_error(text: &str) {
        host::write_stderr(text.as_bytes());
    }

    pub(crate) fn print_raw(text: &str) {
        host::write_stdout(text.as_bytes());
    }

    pub(super) fn stdout_is_terminal() -> bool {
        host::stdout_is_terminal()
    }

    /// One: cases run serially, whatever was asked for.
    pub(super) const fn threads(_requested: Option<usize>) -> usize {
        1
    }

    pub(crate) fn report_exit(status: u8) {
        host::exit(status);
    }

    /// Hand the host the rest of the run's output as it will read if the case
    /// `name` ends the module: its `FAILED` result, the failure sections, the
    /// count of the `not_run` cases after it, and the tally.
    pub(super) fn arm(
        report: &mut Report,
        name: &str,
        not_run: usize,
        started: &Stopwatch,
    ) -> bool {
        report.line(name, &Outcome::Failed(String::new()));
        report.summary(
            host::ELAPSED_SLOT,
            Some((name, host::MESSAGE_SLOT)),
            not_run,
        );
        host::arm(name, &report.buffer, started.0);
        true
    }

    pub(super) fn disarm() {
        host::disarm();
    }

    pub(super) fn fail_armed(message: &str) {
        host::fail(message);
    }

    /// The run's start, in the host's milliseconds.
    pub(crate) struct Stopwatch(f64);

    impl Stopwatch {
        pub(crate) fn start() -> Self {
            Self(host::now_millis())
        }

        pub(crate) fn seconds(&self) -> f64 {
            (host::now_millis() - self.0) / 1000.0
        }
    }

    /// The host's standard output, which takes the bytes as they are.
    pub(super) struct Console;

    impl Console {
        pub(super) const fn new() -> Self {
            Self
        }
    }

    impl Write for Console {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            host::write_stdout(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
}
