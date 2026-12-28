// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Running a property: cases, rejects, shrinking and the failure report.

use std::any::Any;
use std::cell::{Cell, Ref, RefCell};
use std::fmt;
use std::panic::{self, AssertUnwindSafe};

use super::choices::{Choices, Invalid};
use super::strategy::Strategy;
use crate::rng::{SplitMix64, Xoshiro256};

/// The environment variable that replaces every property's default seed.
pub const SEED_VARIABLE: &str = "THIN_RUST_PROP_SEED";

/// The environment variable [`cases_from_env`] reads.
pub const CASES_VARIABLE: &str = "THIN_RUST_PROP_CASES";

/// How a property runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Passing cases required. Rejected cases do not count.
    pub cases: u32,
    /// Rejected candidates — filter misses, unmet sizes, failed transition
    /// preconditions and [`crate::prop_assume!`] — tolerated over the whole
    /// run before it fails.
    pub max_rejects: u32,
    /// Candidate replays the shrinker may spend on one failure.
    pub max_shrink_iters: u32,
}

impl Default for Config {
    /// 256 cases, 65 536 rejects, 8 192 shrink replays.
    fn default() -> Self {
        Self {
            cases: 256,
            max_rejects: 65_536,
            max_shrink_iters: 8_192,
        }
    }
}

impl Config {
    /// The default configuration with `cases` cases.
    ///
    /// # Panics
    ///
    /// When `cases` is zero.
    #[must_use]
    pub fn with_cases(cases: u32) -> Self {
        assert!(cases > 0, "a property must run at least one case");
        Self {
            cases,
            ..Self::default()
        }
    }

    /// The default configuration with `cases_from_env(default)` cases (see
    /// [`cases_from_env`]): `THIN_RUST_PROP_CASES` when it is set, `default` otherwise.
    ///
    /// # Panics
    ///
    /// As [`cases_from_env`], and when the count is zero.
    #[must_use]
    pub fn with_env_cases(default: u32) -> Self {
        Self::with_cases(cases_from_env(default))
    }
}

/// `THIN_RUST_PROP_CASES` when it is set, `default` otherwise: the case count of
/// a property whose owner wants a deeper search available on demand. A value
/// that is not a positive integer is refused rather than ignored.
///
/// # Panics
///
/// When the variable is set to anything but a positive integer.
#[must_use]
pub fn cases_from_env(default: u32) -> u32 {
    variable(CASES_VARIABLE).map_or(default, |text| {
        parse_cases(&text).unwrap_or_else(|error| panic!("{CASES_VARIABLE}: {error}"))
    })
}

/// The deterministic default seed of the property named `name`: FNV-1a over
/// the name, finalised by `SplitMix64`. No property ever reads OS entropy.
#[must_use]
pub fn seed_for(name: &str) -> u64 {
    SplitMix64::new(thin_rust_fnv::fnv1a64(name.as_bytes())).next_u64()
}

/// Whether `digits` is one or more digits of `radix` and nothing else. The
/// standard integer parsers also take a leading `+`, which neither variable
/// spells.
fn only_digits(digits: &str, radix: u32) -> bool {
    !digits.is_empty() && digits.chars().all(|digit| digit.is_digit(radix))
}

/// Parse a case count as `THIN_RUST_PROP_CASES` spells it: a positive decimal
/// integer, digits only.
///
/// # Errors
///
/// Zero, a sign, a character that is no digit, and a number beyond `u32`. The
/// message quotes the text.
pub fn parse_cases(text: &str) -> Result<u32, String> {
    let text = text.trim();
    match text.parse::<u32>() {
        Ok(cases) if cases > 0 && only_digits(text, 10) => Ok(cases),
        _ => Err(format!("`{text}` is not a positive integer")),
    }
}

/// Parse a seed as `THIN_RUST_PROP_SEED` spells it: decimal digits, or
/// hexadecimal digits after `0x`, with no sign.
///
/// # Errors
///
/// A sign, a character that is no digit of the base, and a number beyond
/// `u64`. The message quotes the text.
pub fn parse_seed(text: &str) -> Result<u64, String> {
    let text = text.trim();
    let (digits, radix) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => (hex, 16),
        None => (text, 10),
    };
    let refused =
        |reason: String| format!("`{text}` is not a seed (decimal, or hex after 0x): {reason}");
    if !only_digits(digits, radix) {
        return Err(refused(format!("expected only base-{radix} digits")));
    }
    u64::from_str_radix(digits, radix).map_err(|error| refused(error.to_string()))
}

fn seed_from_env(name: &str) -> u64 {
    variable(SEED_VARIABLE).map_or_else(
        || seed_for(name),
        |text| parse_seed(&text).unwrap_or_else(|error| panic!("{SEED_VARIABLE}: {error}")),
    )
}

/// The environment variable `name`, or `None` where it is not set.
///
/// On `wasm32` it comes from the host of the test runner, since the standard
/// library has no environment there.
#[cfg(target_arch = "wasm32")]
fn variable(name: &str) -> Option<String> {
    crate::host::env_var(name)
}

/// The environment variable `name`, or `None` where it is not set. A value that
/// is not Unicode panics, since it would otherwise be ignored.
#[cfg(not(target_arch = "wasm32"))]
fn variable(name: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(text) => Some(text),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(text)) => {
            panic!("{name} is not Unicode: {}", text.display())
        }
    }
}

/// Why one case did not pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestCaseError {
    /// The property is false for this input.
    Fail(String),
    /// The input is outside the property's domain; draw another.
    Reject(String),
}

impl TestCaseError {
    /// A failure with `message`.
    pub fn fail(message: impl Into<String>) -> Self {
        Self::Fail(message.into())
    }

    /// A rejection with `reason`.
    pub fn reject(reason: impl Into<String>) -> Self {
        Self::Reject(reason.into())
    }
}

impl fmt::Display for TestCaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fail(message) => write!(f, "{message}"),
            Self::Reject(reason) => write!(f, "rejected: {reason}"),
        }
    }
}

impl<E: std::error::Error> From<E> for TestCaseError {
    fn from(error: E) -> Self {
        Self::Fail(error.to_string())
    }
}

/// What a passing run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunSummary {
    /// Passing cases, which is always the configured count.
    pub cases: u32,
    /// Rejected candidates along the way.
    pub rejects: u32,
}

/// A failing property, shrunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedCase {
    /// The property's name.
    pub name: String,
    /// The seed the run used.
    pub seed: u64,
    /// Cases that passed before the failure.
    pub passed: u32,
    /// The failure message of the shrunk input.
    pub message: String,
    /// The shrunk input, `Debug`-formatted.
    pub minimal: String,
    /// The shrunk input's choice sequence, as [`Choices::from_hex`] reads it.
    pub choices_hex: String,
    /// Shrinks accepted on the way from the first failure to `minimal`.
    pub shrinks: u32,
}

/// Why a run failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// A case failed; the report carries the shrunk input.
    Failed(Box<FailedCase>),
    /// The run rejected more candidates than [`Config::max_rejects`].
    TooManyRejects {
        /// The property's name.
        name: String,
        /// The seed the run used.
        seed: u64,
        /// Cases that passed before the budget ran out.
        passed: u32,
        /// The rejecter that exhausted the budget.
        reason: String,
    },
    /// A generator exceeded the per-value draw limit; retrying cannot turn
    /// that programming error into a valid property sample.
    GeneratorOverrun {
        /// The property's name.
        name: String,
        /// The seed the run used.
        seed: u64,
        /// Cases that passed before the runaway value.
        passed: u32,
    },
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(case) => write!(
                f,
                "property `{}` failed after {} passing case(s): {}\n\
                 minimal failing input: {}\n\
                 choice sequence (hex, for Choices::from_hex): {}\n\
                 seed: {:#018x} ({} shrink(s)); rerun the same cases with {}={:#x}",
                case.name,
                case.passed,
                case.message,
                case.minimal,
                if case.choices_hex.is_empty() {
                    "(empty)"
                } else {
                    &case.choices_hex
                },
                case.seed,
                case.shrinks,
                SEED_VARIABLE,
                case.seed,
            ),
            Self::TooManyRejects {
                name,
                seed,
                passed,
                reason,
            } => write!(
                f,
                "property `{name}` exhausted its reject budget after {passed} passing case(s); \
                 the last rejection was: {reason} (seed {seed:#018x})"
            ),
            Self::GeneratorOverrun { name, seed, passed } => write!(
                f,
                "property `{name}` exceeded the generator draw limit after {passed} passing case(s) \
                 (seed {seed:#018x})"
            ),
        }
    }
}

impl std::error::Error for Failure {}

/// Runs one property under a [`Config`] and a deterministic seed.
#[derive(Debug, Clone)]
pub struct Runner {
    config: Config,
    name: String,
    seed: u64,
    retained_draw_bytes: usize,
}

/// A failed property or a run that did too little useful work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverageError {
    /// The property failed before reaching its required case count.
    Property(Failure),
    /// Fewer passing cases exercised the requested behavior than required.
    Insufficient {
        /// Required hits.
        minimum: u32,
        /// Passing cases that exercised the behavior.
        hits: u32,
        /// Total number of passing cases.
        cases: u32,
    },
}

impl fmt::Display for CoverageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Property(failure) => failure.fmt(f),
            Self::Insufficient {
                minimum,
                hits,
                cases,
            } => write!(
                f,
                "only {hits} of {cases} cases exercised the behavior, expected at least {minimum}"
            ),
        }
    }
}

impl std::error::Error for CoverageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Property(failure) => Some(failure),
            Self::Insufficient { .. } => None,
        }
    }
}

// A borrowed case lives through one callback. The borrow ends on unwind as
// well, so shrinking and replay can safely reuse the same storage.
struct Buffered<'a, T, F> {
    storage: &'a RefCell<T>,
    fill: F,
}

impl<'a, T: fmt::Debug, F> Strategy for Buffered<'a, T, F>
where
    F: Fn(&mut Choices, &mut T) -> Result<(), Invalid>,
{
    type Value = Ref<'a, T>;

    fn generate(&self, choices: &mut Choices) -> Result<Self::Value, Invalid> {
        (self.fill)(choices, &mut self.storage.borrow_mut())?;
        Ok(self.storage.borrow())
    }
}

enum Outcome {
    Pass,
    Reject(String),
    Fail(String),
    Invalid(Invalid),
}

impl Runner {
    /// A runner for the property named `name`, seeded from
    /// `THIN_RUST_PROP_SEED` when it is set and from `seed_for(name)`
    /// ([`seed_for`]) otherwise.
    ///
    /// # Panics
    ///
    /// When the variable is set to anything but a seed, or `config.cases` is
    /// zero.
    #[must_use]
    pub fn new(config: Config, name: &str) -> Self {
        Self::with_seed(config, name, seed_from_env(name))
    }

    /// A runner with an explicit seed, ignoring the environment.
    ///
    /// # Panics
    ///
    /// When `config.cases` is zero.
    #[must_use]
    pub fn with_seed(config: Config, name: &str, seed: u64) -> Self {
        assert!(config.cases > 0, "a property must run at least one case");
        Self {
            config,
            name: name.to_owned(),
            seed,
            retained_draw_bytes: 64 * 1024,
        }
    }

    /// Keep at most `bytes` of draw storage between random cases (default
    /// 64 KiB). A zero limit releases it after each case. This leaves input
    /// storage, the draw count limit and the seeded stream unchanged.
    #[must_use]
    pub const fn with_retained_draw_bytes(mut self, bytes: usize) -> Self {
        self.retained_draw_bytes = bytes;
        self
    }

    /// Run a byte-vector strategy with one reusable buffer for the run.
    /// Its cases and replay sequences match [`Self::run`] with the same strategy.
    ///
    /// # Errors
    ///
    /// The failures of [`Self::run`], including exhaustion of either budget.
    pub fn run_bytes<S: Strategy<Value = u8>>(
        &self,
        strategy: &super::collection::VecStrategy<S>,
        test: impl Fn(&[u8]) -> Result<(), TestCaseError>,
    ) -> Result<RunSummary, Failure> {
        let buffer = RefCell::new(Vec::new());
        self.run(
            &Buffered {
                storage: &buffer,
                fill: |c: &mut Choices, out: &mut Vec<u8>| strategy.fill(c, out),
            },
            |bytes| test(&bytes),
        )
    }

    /// Run a [text strategy](super::text) with one reusable string for the run.
    /// Its cases and replay sequences match [`Self::run`] with the same strategy.
    ///
    /// # Errors
    ///
    /// The failures of [`Self::run`], including exhaustion of either budget.
    pub fn run_text(
        &self,
        strategy: &super::text::Text<'_>,
        test: impl Fn(&str) -> Result<(), TestCaseError>,
    ) -> Result<RunSummary, Failure> {
        let buffer = RefCell::new(String::new());
        self.run(
            &Buffered {
                storage: &buffer,
                fill: |c: &mut Choices, out: &mut String| strategy.fill(c, out),
            },
            |text| test(&text),
        )
    }

    /// Count passing cases returning `Ok(true)` as hits. Return the summary
    /// and hit count once all cases pass and at least `minimum` hit.
    ///
    /// # Errors
    ///
    /// [`CoverageError::Property`] on any failure of [`Self::run`].
    /// [`CoverageError::Insufficient`] when too few cases hit.
    pub fn run_covered<S: Strategy + ?Sized>(
        &self,
        strategy: &S,
        minimum: u32,
        test: impl Fn(S::Value) -> Result<bool, TestCaseError>,
    ) -> Result<(RunSummary, u32), CoverageError> {
        let hits = Cell::new(0_u32);
        let summary = self
            .run(strategy, |value| {
                if test(value)? {
                    hits.set(hits.get().saturating_add(1));
                }
                Ok(())
            })
            .map_err(CoverageError::Property)?;
        let hits = hits.get();
        if hits < minimum {
            return Err(CoverageError::Insufficient {
                minimum,
                hits,
                cases: summary.cases,
            });
        }
        Ok((summary, hits))
    }

    /// The seed the runner draws its cases from.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Run `test` over `config.cases` passing inputs from `strategy`. The
    /// first failure — a returned [`TestCaseError::Fail`] or a panic — is
    /// shrunk and reported.
    ///
    /// # Errors
    ///
    /// The shrunk failure of the first failing case, an exhausted reject
    /// budget, and a generator that draws without end.
    pub fn run<S, F>(&self, strategy: &S, test: F) -> Result<RunSummary, Failure>
    where
        S: Strategy + ?Sized,
        F: Fn(S::Value) -> Result<(), TestCaseError>,
    {
        #[cfg(target_arch = "wasm32")]
        let _running = running::enter(&self.name, self.seed);
        let mut stream = Xoshiro256::from_seed(self.seed);
        let mut choices = Choices::random_with_budget(stream.next_u64(), self.config.max_rejects);
        let mut passed = 0u32;
        loop {
            let outcome = evaluate(strategy, &test, &mut choices);
            let rejects_left = choices.rejects_left();
            let reason = match outcome {
                Outcome::Pass => {
                    passed += 1;
                    if passed == self.config.cases {
                        return Ok(RunSummary {
                            cases: passed,
                            rejects: self.config.max_rejects - rejects_left,
                        });
                    }
                    choices.restart_random(
                        stream.next_u64(),
                        rejects_left,
                        self.retained_draw_bytes,
                    );
                    continue;
                }
                Outcome::Fail(message) => {
                    #[cfg(target_arch = "wasm32")]
                    running::failed(&choices, &message);
                    return Err(self.shrink(
                        strategy,
                        &test,
                        choices.values().collect(),
                        message,
                        passed,
                    ));
                }
                Outcome::Invalid(Invalid::RejectLimit) => choices
                    .take_reject_reason()
                    .unwrap_or_else(|| "a generator rejected its candidates".to_owned()),
                Outcome::Invalid(Invalid::Overrun) => {
                    return Err(Failure::GeneratorOverrun {
                        name: self.name.clone(),
                        seed: self.seed,
                        passed,
                    });
                }
                Outcome::Reject(reason) => reason,
            };
            if rejects_left == 0 {
                return Err(Failure::TooManyRejects {
                    name: self.name.clone(),
                    seed: self.seed,
                    passed,
                    reason,
                });
            }
            choices.restart_random(
                stream.next_u64(),
                rejects_left - 1,
                self.retained_draw_bytes,
            );
        }
    }

    fn shrink<S, F>(
        &self,
        strategy: &S,
        test: &F,
        values: Vec<u64>,
        message: String,
        passed: u32,
    ) -> Failure
    where
        S: Strategy + ?Sized,
        F: Fn(S::Value) -> Result<(), TestCaseError>,
    {
        let mut shrinker = Shrinker {
            strategy,
            test,
            best: values,
            replay: Choices::replay_values(Vec::new()),
            message,
            budget: self.config.max_shrink_iters,
            shrinks: 0,
        };
        shrinker.run();
        let mut replay = shrinker.replay;
        replay.edit_replay(&shrinker.best, |_| {});
        let minimal = match panic::catch_unwind(AssertUnwindSafe(|| strategy.generate(&mut replay)))
        {
            Ok(Ok(value)) => format!("{value:?}"),
            Ok(Err(invalid)) => format!("(the shrunk sequence no longer generates: {invalid})"),
            Err(payload) => format!("(generation panicked: {})", panic_message(payload.as_ref())),
        };
        Failure::Failed(Box::new(FailedCase {
            name: self.name.clone(),
            seed: self.seed,
            passed,
            message: shrinker.message,
            minimal,
            choices_hex: replay.to_hex(),
            shrinks: shrinker.shrinks,
        }))
    }
}

/// Run `test` over `strategy` under `config`, seeded for `name`, and panic
/// with the shrunk report if it fails. This is what [`crate::prop_test!`]
/// expands to.
///
/// # Panics
///
/// When the property fails, with the text of the [`Failure`], and on what
/// [`Runner::new`] refuses.
pub fn run_test<S, F>(config: &Config, name: &str, strategy: &S, test: F)
where
    S: Strategy + ?Sized,
    F: Fn(S::Value) -> Result<(), TestCaseError>,
{
    if let Err(failure) = Runner::new(config.clone(), name).run(strategy, test) {
        panic!("{failure}");
    }
}

/// The value `strategy` generates from the hexadecimal choice sequence `hex`
/// — how a stored counterexample is replayed.
///
/// # Panics
///
/// When `hex` is not hexadecimal or does not generate a value.
pub fn replay<S: Strategy + ?Sized>(strategy: &S, hex: &str) -> S::Value {
    let mut choices = Choices::from_hex(hex).unwrap_or_else(|error| panic!("{error}"));
    strategy.generate(&mut choices).unwrap_or_else(|invalid| {
        panic!("the choice sequence does not generate a value: {invalid}")
    })
}

/// What the harness reports about a property when a panic ends the module.
///
/// Only `wasm32` has it. Elsewhere the panic is caught, and the property reports
/// its failure itself.
#[cfg(target_arch = "wasm32")]
mod running {
    use std::cell::RefCell;
    use std::fmt::Write as _;

    use super::{Choices, SEED_VARIABLE};

    /// The most choices that a report prints. The seed makes a longer input
    /// again.
    const MOST_CHOICES: usize = 1024;

    thread_local! {
        /// The properties that run now, the innermost last.
        static RUNNING: RefCell<Vec<Property>> = const { RefCell::new(Vec::new()) };
    }

    struct Property {
        name: String,
        seed: u64,
        stage: Stage,
        input: Input,
    }

    enum Stage {
        /// The generator makes the input of the next case.
        Generating,
        /// The case runs on this input.
        Testing,
        /// A case returned a failure, and the shrinking looks for a simpler
        /// input than this one, which fails with the message.
        Shrinking(String),
    }

    /// The record of an input as far as a report prints it.
    #[derive(Default)]
    struct Input {
        bytes: Vec<u8>,
        draws: usize,
    }

    impl Input {
        fn record(&mut self, choices: &Choices) {
            self.bytes.clear();
            self.draws = choices.len();
            if self.draws <= MOST_CHOICES {
                choices.write_bytes(&mut self.bytes);
            }
        }

        fn describe(&self) -> String {
            if self.draws > MOST_CHOICES {
                format!("({} choices, too many to print)", self.draws)
            } else if self.bytes.is_empty() {
                "(empty)".to_owned()
            } else {
                thin_rust_hex::encode(&self.bytes)
            }
        }
    }

    /// Ends the property that [`enter`] began.
    pub(super) struct Leave;

    impl Drop for Leave {
        fn drop(&mut self) {
            RUNNING.with_borrow_mut(Vec::pop);
        }
    }

    pub(super) fn enter(name: &str, seed: u64) -> Leave {
        RUNNING.with_borrow_mut(|running| {
            running.push(Property {
                name: name.to_owned(),
                seed,
                stage: Stage::Generating,
                input: Input::default(),
            });
        });
        Leave
    }

    fn update(set: impl FnOnce(&mut Property)) {
        RUNNING.with_borrow_mut(|running| {
            if let Some(property) = running.last_mut() {
                set(property);
            }
        });
    }

    /// A case begins. The failure that is being shrunk stays the one to report.
    pub(super) fn generating() {
        update(|p| {
            if matches!(p.stage, Stage::Testing) {
                p.stage = Stage::Generating;
            }
        });
    }

    /// The input of the case is made.
    pub(super) fn testing(choices: &Choices) {
        update(|p| {
            if !matches!(p.stage, Stage::Shrinking(_)) {
                p.input.record(choices);
                p.stage = Stage::Testing;
            }
        });
    }

    /// The input of `choices` is the simplest one so far that fails.
    pub(super) fn failed(choices: &Choices, message: &str) {
        update(|p| {
            p.input.record(choices);
            p.stage = Stage::Shrinking(message.to_owned());
        });
    }

    /// The seed and the input of each property that a panic interrupts, the
    /// innermost first. Empty where none runs.
    pub(crate) fn interrupted() -> String {
        RUNNING.with_borrow(|running| {
            let mut text = String::new();
            for Property {
                name,
                seed,
                stage,
                input,
            } in running.iter().rev()
            {
                let _ = match stage {
                    Stage::Generating => writeln!(
                        text,
                        "property `{name}` ended here: the generator of the next case panicked"
                    ),
                    Stage::Testing => writeln!(
                        text,
                        "property `{name}` ended here, unshrunk: a panic ends a wasm32 run. \
                         prop_assert! returns the failure and is shrunk\n\
                         choice sequence (hex, for Choices::from_hex): {}",
                        input.describe()
                    ),
                    Stage::Shrinking(message) => writeln!(
                        text,
                        "property `{name}` had failed before this panic: {message}\n\
                         the shrinking ended with this panic\n\
                         choice sequence of the simplest failure so far \
                         (hex, for Choices::from_hex): {}",
                        input.describe()
                    ),
                };
                let _ = writeln!(
                    text,
                    "seed: {seed:#018x}; rerun the same cases with {SEED_VARIABLE}={seed:#x}"
                );
            }
            text
        })
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use running::interrupted;

fn evaluate<S, F>(strategy: &S, test: &F, choices: &mut Choices) -> Outcome
where
    S: Strategy + ?Sized,
    F: Fn(S::Value) -> Result<(), TestCaseError>,
{
    #[cfg(target_arch = "wasm32")]
    running::generating();
    let result = panic::catch_unwind(AssertUnwindSafe(|| match strategy.generate(choices) {
        Err(invalid) => Outcome::Invalid(invalid),
        Ok(value) => {
            #[cfg(target_arch = "wasm32")]
            running::testing(choices);
            match test(value) {
                Ok(()) => Outcome::Pass,
                Err(TestCaseError::Fail(message)) => Outcome::Fail(message),
                Err(TestCaseError::Reject(reason)) => Outcome::Reject(reason),
            }
        }
    }));
    result.unwrap_or_else(|payload| {
        Outcome::Fail(format!("panicked: {}", panic_message(payload.as_ref())))
    })
}

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    crate::harness::panic_message(payload).unwrap_or("a panic with a non-string payload")
}

/// Minimises a failing choice sequence by replaying edited copies of it.
struct Shrinker<'a, S: ?Sized, F> {
    strategy: &'a S,
    test: &'a F,
    best: Vec<u64>,
    replay: Choices,
    message: String,
    budget: u32,
    shrinks: u32,
}

impl<S, F> Shrinker<'_, S, F>
where
    S: Strategy + ?Sized,
    F: Fn(S::Value) -> Result<(), TestCaseError>,
{
    /// Compare the draws actually taken, first by length and then
    /// lexicographically. A shorter sequence wins even with a larger first draw.
    fn consider(&mut self, edit: impl FnOnce(&mut Vec<u64>)) -> bool {
        if self.budget == 0 {
            return false;
        }
        self.budget -= 1;
        self.replay.edit_replay(&self.best, edit);
        if let Outcome::Fail(message) = evaluate(self.strategy, self.test, &mut self.replay)
            && self
                .replay
                .len()
                .cmp(&self.best.len())
                .then_with(|| self.replay.values().cmp(self.best.iter().copied()))
                .is_lt()
        {
            #[cfg(target_arch = "wasm32")]
            running::failed(&self.replay, &message);
            self.best.clear();
            self.best.extend(self.replay.values());
            self.message = message;
            self.shrinks += 1;
            return true;
        }
        false
    }

    fn run(&mut self) {
        loop {
            let before = self.shrinks;
            self.delete_spans();
            self.lower_and_delete();
            self.zero_spans();
            self.minimise_each();
            self.redistribute();
            self.sort_adjacent();
            if self.shrinks == before || self.budget == 0 {
                return;
            }
        }
    }

    /// Remove runs of 8, 4, 2 and 1 choices, from the end backwards.
    fn delete_spans(&mut self) {
        for width in [8, 4, 2, 1] {
            let mut start = self.best.len().saturating_sub(width);
            loop {
                if start + width <= self.best.len() {
                    self.consider(|candidate| {
                        candidate.drain(start..start + width);
                    });
                }
                if start == 0 || self.budget == 0 {
                    break;
                }
                start -= 1;
            }
        }
    }

    /// Lower a choice by one and delete a nearby later choice with it: the
    /// edit that shortens a collection whose length was drawn up front (a
    /// `prop_flat_map` from a length to a vector of exactly that length),
    /// which neither edit makes alone.
    fn lower_and_delete(&mut self) {
        const REACH: usize = 16;
        let mut index = 0;
        while index < self.best.len() && self.budget > 0 {
            if self.best[index] > 0 {
                for later in index + 1..(index + 1 + REACH).min(self.best.len()) {
                    if self.consider(|candidate| {
                        candidate[index] -= 1;
                        candidate.remove(later);
                    }) || self.budget == 0
                    {
                        break;
                    }
                }
            }
            index += 1;
        }
    }

    /// Zero runs of 8, 4 and 2 choices that are not already zero.
    fn zero_spans(&mut self) {
        for width in [8, 4, 2] {
            let mut start = 0;
            while start + width <= self.best.len() && self.budget > 0 {
                if self.best[start..start + width]
                    .iter()
                    .any(|&value| value != 0)
                {
                    self.consider(|candidate| candidate[start..start + width].fill(0));
                }
                start += 1;
            }
        }
    }

    /// Lower each choice as far as it will go: zero first, then a binary
    /// search between the highest value known to pass and the lowest known to
    /// fail, then one below the result.
    fn minimise_each(&mut self) {
        let mut index = 0;
        while index < self.best.len() && self.budget > 0 {
            self.minimise(index);
            index += 1;
        }
    }

    fn minimise(&mut self, index: usize) {
        let current = self.best[index];
        if current == 0 || self.consider(|candidate| candidate[index] = 0) {
            return;
        }
        let mut low = 0u64;
        let mut high = current;
        while high - low > 1 && self.budget > 0 {
            let middle = low + (high - low) / 2;
            if self.consider(|candidate| candidate[index] = middle) {
                if index >= self.best.len() {
                    return;
                }
                high = self.best[index].min(middle);
            } else {
                low = middle;
            }
        }
    }

    /// Move as much as possible of a choice's value onto a nearby later one.
    /// The total is kept, so a property over a sum still fails, while the
    /// earlier choice — and with it the whole sequence, lexicographically —
    /// gets smaller; a zeroed choice is then deletable.
    fn redistribute(&mut self) {
        const REACH: usize = 16;
        let mut index = 0;
        while index < self.best.len() && self.budget > 0 {
            let mut later = index + 1;
            while later < (index + 1 + REACH).min(self.best.len())
                && self.best[index] > 0
                && self.budget > 0
            {
                // The whole value first, then halves of it down to one.
                let mut amount = self.best[index];
                while amount > 0
                    && self.budget > 0
                    && !self.consider(|candidate| {
                        candidate[index] -= amount;
                        candidate[later] = candidate[later].saturating_add(amount);
                    })
                {
                    amount /= 2;
                }
                if later >= self.best.len() || index >= self.best.len() {
                    return;
                }
                later += 1;
            }
            index += 1;
        }
    }

    /// Swap adjacent choices that are out of order.
    fn sort_adjacent(&mut self) {
        let mut index = 0;
        while index + 1 < self.best.len() && self.budget > 0 {
            if self.best[index] > self.best[index + 1] {
                self.consider(|candidate| candidate.swap(index, index + 1));
            }
            index += 1;
        }
    }
}
