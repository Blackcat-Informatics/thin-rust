// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One benchmark's estimates, and the fixed-schema JSON file that carries them.
//!
//! # The estimates file
//!
//! Each measured benchmark writes
//! `<store>/<group>[/<function>][/<parameter>]/<record>/estimates.json`, where
//! `<record>` is `new` for the latest run or the name given to
//! `--save-baseline`. The file names no benchmark: its path is its identity.
//! Its one object has exactly these members, written in this order, and a
//! reader refuses a missing, repeated or unknown member:
//!
//! | Member | JSON type | Meaning |
//! |---|---|---|
//! | `schema` | integer | `1`, this layout. |
//! | `unit` | string | `"ns"`: every time below is nanoseconds per iteration. |
//! | `median` | number | The median of `samples`. |
//! | `mad` | number | The median absolute deviation of `samples` from `median`, unscaled. |
//! | `ci_low`, `ci_high` | number | The bootstrap percentile interval of the median at `confidence`. |
//! | `confidence` | number | `0.95`. |
//! | `resamples` | integer | The bootstrap's resample count. |
//! | `iterations_per_sample` | integer | How many iterations each sample timed. |
//! | `samples` | array of numbers | Each sample's time per iteration, in collection order. |
//! | `outliers` | object | `low_severe`, `low_mild`, `high_mild`, `high_severe`: Tukey-fence counts over `samples`. |
//! | `throughput` | object or `null` | `{"kind": "bytes" \| "elements", "per_iteration": <integer>}`, as the benchmark declared it. |
//!
//! Numbers are written in Rust's shortest round-trip decimal form, so reading
//! a file back yields the same `f64` values bit for bit. The writer refuses a
//! non-finite number rather than write a file JSON cannot express. Strings are
//! only the schema's own constants, so the file never needs an escape; the
//! reader refuses one.

use std::borrow::Cow;
use std::fmt::{self, Write as _};
use thin_rust_json::{Event, Kind, Limits, Reader};

use super::Throughput;
use super::stats::{self, CONFIDENCE, Outliers, RESAMPLES};

/// The layout version [`Estimates::to_json`] writes and [`Estimates::from_json`] reads.
pub const SCHEMA: u64 = 1;

/// The one time unit of an estimates file.
pub const UNIT: &str = "ns";

/// One benchmark's statistical estimates per iteration. Its file
/// names nanoseconds; [`CountReport`] supplies explicit count units and context.
#[derive(Debug, Clone, PartialEq)]
pub struct Estimates {
    /// The median of [`samples`](Self::samples).
    pub median: f64,
    /// The median absolute deviation from the median, unscaled.
    pub mad: f64,
    /// The lower bound of the median's bootstrap interval.
    pub ci_low: f64,
    /// The upper bound of the median's bootstrap interval.
    pub ci_high: f64,
    /// The interval's confidence level.
    pub confidence: f64,
    /// The bootstrap's resample count.
    pub resamples: u64,
    /// How many iterations each sample timed.
    pub iterations_per_sample: u64,
    /// Each sample's time per iteration, in collection order.
    pub samples: Vec<f64>,
    /// Tukey-fence outlier counts over the samples.
    pub outliers: Outliers,
    /// The work one iteration does, when the benchmark declared it.
    pub throughput: Option<Throughput>,
}

impl Estimates {
    /// The value that a file's members are read into.
    const EMPTY: Self = Self {
        median: 0.0,
        mad: 0.0,
        ci_low: 0.0,
        ci_high: 0.0,
        confidence: 0.0,
        resamples: 0,
        iterations_per_sample: 0,
        samples: Vec::new(),
        outliers: Outliers {
            low_severe: 0,
            low_mild: 0,
            high_mild: 0,
            high_severe: 0,
        },
        throughput: None,
    };

    /// The estimates of `samples` (nanoseconds per iteration, each timed over
    /// `iterations_per_sample` iterations), with the bootstrap seeded at
    /// `seed`.
    #[must_use]
    pub fn from_samples(
        samples: Vec<f64>,
        iterations_per_sample: u64,
        throughput: Option<Throughput>,
        seed: u64,
    ) -> Self {
        let (median, mad, outliers, mut scratch) = stats::summarize(&samples);
        let interval = stats::median_interval(&samples, RESAMPLES, CONFIDENCE, seed, &mut scratch);
        Self {
            median,
            mad,
            ci_low: interval.low,
            ci_high: interval.high,
            confidence: CONFIDENCE,
            resamples: RESAMPLES as u64,
            iterations_per_sample,
            outliers,
            samples,
            throughput,
        }
    }

    /// The estimates file's text.
    ///
    /// # Errors
    ///
    /// A number that is not finite, and text that would need an escape.
    pub fn to_json(&self) -> Result<String, EstimatesError> {
        self.write_json(None)
    }

    fn write_json(&self, count: Option<&CountReport>) -> Result<String, EstimatesError> {
        let mut out = String::with_capacity(384 + 24 * self.samples.len());
        self.append(&mut out, count)?;
        Ok(out)
    }

    /// Append one estimates document to reusable storage.
    ///
    /// # Errors
    /// Returns an error for a non-finite number. The destination stays unchanged.
    pub fn write_json_into(&self, out: &mut String) -> Result<(), EstimatesError> {
        self.append(out, None)
    }

    fn append(&self, out: &mut String, count: Option<&CountReport>) -> Result<(), EstimatesError> {
        let numbers = [
            ("median", self.median),
            ("mad", self.mad),
            ("ci_low", self.ci_low),
            ("ci_high", self.ci_high),
            ("confidence", self.confidence),
        ];
        for (name, value) in numbers
            .into_iter()
            .chain(self.samples.iter().map(|&x| ("samples", x)))
        {
            if !value.is_finite() {
                return Err(EstimatesError(format!(
                    "`{name}` is {value}, which JSON cannot express"
                )));
            }
        }
        let (schema, unit) = count.map_or((SCHEMA, UNIT), |report| (2, report.context.unit.name()));
        let _ = writeln!(out, "{{\n  \"schema\": {schema},\n  \"unit\": \"{unit}\",");
        if let Some(report) = count {
            let _ = writeln!(out, "  \"bootstrap_seed\": {},", report.seed);
            let context = &report.context;
            let _ = writeln!(out, "  \"threads\": {},", context.threads);
            let _ = writeln!(out, "  \"fixture\": \"{}\",", context.fixture);
            let _ = writeln!(out, "  \"boundary\": \"{}\",", context.boundary);
            array(out, "raw_samples", &report.raw_samples);
        }
        for (name, value) in numbers {
            let _ = writeln!(out, "  \"{name}\": {value},");
        }
        let _ = writeln!(out, "  \"resamples\": {},", self.resamples);
        let _ = writeln!(
            out,
            "  \"iterations_per_sample\": {},",
            self.iterations_per_sample
        );
        array(out, "samples", &self.samples);
        let o = &self.outliers;
        let _ = writeln!(
            out,
            "  \"outliers\": {{\"low_severe\": {}, \"low_mild\": {}, \"high_mild\": {}, \"high_severe\": {}}},",
            o.low_severe, o.low_mild, o.high_mild, o.high_severe
        );
        out.push_str("  \"throughput\": ");
        if let Some(throughput) = self.throughput {
            let (kind, amount) = match throughput {
                Throughput::Bytes(n) => ("bytes", n),
                Throughput::Elements(n) => ("elements", n),
            };
            let _ = write!(out, "{{\"kind\": \"{kind}\", \"per_iteration\": {amount}}}");
        } else {
            out.push_str("null");
        }
        out.push_str("\n}\n");
        Ok(())
    }

    /// Read an estimates file's text.
    ///
    /// # Errors
    ///
    /// Text that is not a file of this schema: malformed JSON, another schema
    /// number, a missing or unknown member, and values that contradict each
    /// other.
    pub fn from_json(text: &str) -> Result<Self, EstimatesError> {
        ReportReader::new(text)?
            .report(&MEMBERS, false)
            .map(|report| report.estimates)
    }
}

/// The unit of a fixed-work count report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountUnit {
    /// Retired user-mode instructions, with every participating worker covered.
    Instructions,
    /// Successful allocation and reallocation calls.
    AllocationCalls,
    /// Bytes requested by those calls.
    RequestedBytes,
    /// Live allocated-byte change at query return.
    RetainedBytes,
    /// Peak allocated working bytes above the window's opening state.
    PeakBytes,
}

impl CountUnit {
    /// The unit's fixed schema spelling.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Instructions => "instructions",
            Self::AllocationCalls => "allocation_calls",
            Self::RequestedBytes => "requested_bytes",
            Self::RetainedBytes => "retained_bytes",
            Self::PeakBytes => "peak_bytes",
        }
    }

    fn parse(name: &str) -> Result<Self, EstimatesError> {
        match name {
            "instructions" => Ok(Self::Instructions),
            "allocation_calls" => Ok(Self::AllocationCalls),
            "requested_bytes" => Ok(Self::RequestedBytes),
            "retained_bytes" => Ok(Self::RetainedBytes),
            "peak_bytes" => Ok(Self::PeakBytes),
            _ => Err(EstimatesError(format!("unknown count unit `{name}`"))),
        }
    }
}

/// Identity that must match before count records can be compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountContext {
    /// The named count unit.
    pub unit: CountUnit,
    /// Fixed production calls in each measured window.
    pub work: u64,
    /// Pool workers initialized before the window opens.
    pub threads: u64,
    /// Frozen fixture and query identity.
    pub fixture: String,
    /// Public call and returned-result retention boundary.
    pub boundary: String,
}

/// A schema-2 fixed-work count record. Raw totals remain exact integers; the
/// statistical samples are those totals divided by the fixed work count.
#[derive(Debug, Clone, PartialEq)]
pub struct CountReport {
    context: CountContext,
    raw_samples: Vec<i64>,
    estimates: Estimates,
    seed: u64,
}

impl CountReport {
    /// Summarize fixed-work samples with the existing statistical implementation.
    ///
    /// # Errors
    ///
    /// Fewer samples than the statistics need, zero work, a negative sample of
    /// a unit that has none, and an unnamed fixture or boundary.
    pub fn from_samples(
        context: CountContext,
        raw_samples: Vec<i64>,
        seed: u64,
    ) -> Result<Self, EstimatesError> {
        if context.work == 0 || context.threads == 0 || raw_samples.is_empty() {
            return Err(EstimatesError(
                "count work, workers and samples must be nonzero".to_owned(),
            ));
        }
        if context.unit != CountUnit::RetainedBytes && raw_samples.iter().any(|sample| *sample < 0)
        {
            return Err(EstimatesError(
                "a nonnegative count unit has a negative sample".to_owned(),
            ));
        }
        if context.fixture.is_empty() || context.boundary.is_empty() {
            return Err(EstimatesError(
                "count fixture and boundary must be named".to_owned(),
            ));
        }
        validate_text(&context.fixture)?;
        validate_text(&context.boundary)?;
        // The raw integer totals are retained alongside the floating-point
        // statistical projection, so rounding never replaces the measured count.
        #[expect(
            clippy::cast_precision_loss,
            reason = "the raw totals are kept beside the rounded ones"
        )]
        let samples = raw_samples
            .iter()
            .map(|sample| *sample as f64 / context.work as f64)
            .collect();
        let estimates = Estimates::from_samples(samples, context.work, None, seed);
        Ok(Self {
            context,
            raw_samples,
            estimates,
            seed,
        })
    }

    /// The immutable measurement identity.
    #[must_use]
    pub const fn context(&self) -> &CountContext {
        &self.context
    }

    /// Exact window totals in collection order.
    #[must_use]
    pub fn raw_samples(&self) -> &[i64] {
        &self.raw_samples
    }

    /// The immutable statistical projection of the raw totals.
    #[must_use]
    pub const fn estimates(&self) -> &Estimates {
        &self.estimates
    }

    /// The explicit-unit file, in the layout of a time file with members for the count.
    ///
    /// # Errors
    ///
    /// A number that is not finite, and text that would need an escape.
    pub fn to_json(&self) -> Result<String, EstimatesError> {
        self.estimates.write_json(Some(self))
    }

    /// Append one count report to reusable storage.
    ///
    /// # Errors
    /// Returns an error for non-finite estimates. The destination stays unchanged.
    pub fn write_json_into(&self, out: &mut String) -> Result<(), EstimatesError> {
        self.estimates.append(out, Some(self))
    }

    /// Read only schema 2, checking raw totals against their statistical projection.
    ///
    /// # Errors
    ///
    /// Text that is not a file of this schema, and raw totals that do not give
    /// its statistics.
    pub fn from_json(text: &str) -> Result<Self, EstimatesError> {
        ReportReader::new(text)?.report(&COUNT_MEMBERS, true)
    }

    /// Compare matching units, fixed work, workers, fixture and call boundary.
    ///
    /// # Errors
    ///
    /// The first part of the two contexts that differs.
    pub fn check_compatible(&self, base: &Self) -> Result<(), EstimatesError> {
        if self.context != base.context {
            return Err(EstimatesError(format!(
                "incompatible count contexts: {:?} versus {:?}",
                self.context, base.context
            )));
        }
        Ok(())
    }

    /// Compare matching count records with a positive baseline. Signed or
    /// zero-baseline changes must instead be reported in absolute units.
    ///
    /// # Errors
    ///
    /// Those of [`Self::check_compatible`], and a baseline that is not
    /// positive.
    pub fn compare(
        &self,
        record: &str,
        base: &Self,
        seed: u64,
    ) -> Result<super::Change, EstimatesError> {
        self.check_compatible(base)?;
        if base.raw_samples.iter().any(|sample| *sample <= 0) {
            return Err(EstimatesError("relative count comparisons require a positive baseline; report signed or zero-baseline changes in absolute units".to_owned()));
        }
        Ok(super::Change::between(
            record,
            &self.estimates,
            &base.estimates,
            seed,
        ))
    }
}

fn validate_text(text: &str) -> Result<(), EstimatesError> {
    if text.contains(['"', '\\']) || text.chars().any(char::is_control) {
        return Err(EstimatesError(
            "record string contains an escape or control character".to_owned(),
        ));
    }
    Ok(())
}

fn array(out: &mut String, name: &str, values: &[impl fmt::Display]) {
    let _ = write!(out, "  \"{name}\": [");
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{value}");
    }
    out.push_str("],\n");
}

/// A refused estimates file, or a value no file can carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstimatesError(String);

impl fmt::Display for EstimatesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "estimates file: {}", self.0)
    }
}

impl std::error::Error for EstimatesError {}

/// The members of the top-level object, in written order.
const MEMBERS: [&str; 12] = [
    "schema",
    "unit",
    "median",
    "mad",
    "ci_low",
    "ci_high",
    "confidence",
    "resamples",
    "iterations_per_sample",
    "samples",
    "outliers",
    "throughput",
];

const COUNT_MEMBERS: [&str; 17] = [
    "schema",
    "unit",
    "median",
    "mad",
    "ci_low",
    "ci_high",
    "confidence",
    "resamples",
    "iterations_per_sample",
    "samples",
    "outliers",
    "throughput",
    "threads",
    "fixture",
    "boundary",
    "raw_samples",
    "bootstrap_seed",
];

/// The file has one object and at most one level of arrays or child objects.
/// Every string must be plain, so no escape buffer is needed.
struct ReportReader<'a> {
    events: Reader<'a>,
    source: &'a str,
}

impl<'a> ReportReader<'a> {
    fn new(text: &'a str) -> Result<Self, EstimatesError> {
        let limits = Limits {
            input: text.len(),
            depth: 2,
            work: 0,
            ..Limits::default()
        };
        let events = Reader::text(text, limits).map_err(|e| EstimatesError(e.to_string()))?;
        Ok(Self {
            events,
            source: text,
        })
    }

    fn error<T>(&self, message: impl fmt::Display) -> Result<T, EstimatesError> {
        Err(EstimatesError(format!(
            "{message} at byte {}",
            self.events.position()
        )))
    }

    fn event(&mut self) -> Result<Event<'a>, EstimatesError> {
        match self.events.next_event().map_err(|e| self.json_error(e))? {
            Some(event) => Ok(event),
            None => self.error("unexpected end of file"),
        }
    }

    fn string(&mut self) -> Result<&'a str, EstimatesError> {
        match self.event()? {
            Event::String(Cow::Borrowed(text)) => {
                validate_text(text)?;
                Ok(text)
            }
            _ => self.error("expected a plain string"),
        }
    }

    fn number(&mut self) -> Result<&'a str, EstimatesError> {
        match self.event()? {
            Event::Number(text) => Ok(text),
            _ => self.error("expected a number"),
        }
    }

    fn float(&mut self) -> Result<f64, EstimatesError> {
        let text = self.number()?;
        self.finite(text)
    }

    fn finite(&self, lexeme: &str) -> Result<f64, EstimatesError> {
        match lexeme.parse::<f64>() {
            Ok(value) if value.is_finite() => Ok(value),
            _ => self.error(format_args!("`{lexeme}` is not a finite number")),
        }
    }

    fn signed_count(&self, text: &str) -> Result<i64, EstimatesError> {
        match text.parse() {
            Ok(value) => Ok(value),
            Err(_) => self.error(format_args!("`{text}` is not a signed 64-bit count")),
        }
    }

    fn integer(&mut self) -> Result<u64, EstimatesError> {
        let lexeme = self.number()?;
        match lexeme.parse::<u64>() {
            Ok(value) => Ok(value),
            Err(_) => self.error(format_args!("`{lexeme}` is not a non-negative integer")),
        }
    }

    fn numbers<T>(
        &mut self,
        parse: impl Fn(&Self, &str) -> Result<T, EstimatesError>,
    ) -> Result<Vec<T>, EstimatesError> {
        if self.event()? != Event::BeginArray {
            return self.error("expected an array");
        }
        let mut values = Vec::new();
        loop {
            match self.event()? {
                Event::Number(text) => values.push(parse(self, text)?),
                Event::EndArray => return Ok(values),
                _ => return self.error("expected a number or the end of the array"),
            }
        }
    }

    /// Check the members of an open object in any order.
    fn members<const N: usize>(
        &mut self,
        names: &[&str; N],
        mut member: impl FnMut(&mut Self, usize) -> Result<(), EstimatesError>,
    ) -> Result<(), EstimatesError> {
        let mut seen = [false; N];
        loop {
            let name = match self.event()? {
                Event::EndObject => break,
                Event::Key(name) => name,
                _ => return self.error("expected a member name"),
            };
            let Some(index) = names.iter().position(|known| *known == name) else {
                return self.error(format_args!("unknown member `{name}`"));
            };
            if seen[index] {
                return self.error(format_args!("member `{name}` given twice"));
            }
            seen[index] = true;
            member(self, index)?;
        }
        if let Some(index) = seen.iter().position(|seen| !seen) {
            return self.error(format_args!("member `{}` is missing", names[index]));
        }
        Ok(())
    }

    fn report<const N: usize>(
        mut self,
        names: &[&str; N],
        counted: bool,
    ) -> Result<CountReport, EstimatesError> {
        if self.event()? != Event::BeginObject {
            return self.error("expected an estimates object");
        }
        let mut context = CountContext {
            unit: CountUnit::Instructions,
            work: 0,
            threads: 0,
            fixture: String::new(),
            boundary: String::new(),
        };
        let mut raw_samples = Vec::new();
        let mut seed = 0;
        let mut estimates = Estimates::EMPTY;
        self.members(names, |reader, index| {
            match names[index] {
                "schema" => {
                    let schema = reader.integer()?;
                    let expected = if counted { 2 } else { SCHEMA };
                    if schema != expected {
                        return reader.error(format_args!(
                            "schema {schema}; this reader reads schema {expected}"
                        ));
                    }
                }
                "unit" => {
                    let unit = reader.string()?;
                    if counted {
                        context.unit = CountUnit::parse(unit)?;
                    } else if unit != UNIT {
                        return reader.error(format_args!("unit `{unit}`; the unit is `{UNIT}`"));
                    }
                }
                "median" => estimates.median = reader.float()?,
                "mad" => estimates.mad = reader.float()?,
                "ci_low" => estimates.ci_low = reader.float()?,
                "ci_high" => estimates.ci_high = reader.float()?,
                "confidence" => estimates.confidence = reader.float()?,
                "resamples" => estimates.resamples = reader.integer()?,
                "iterations_per_sample" => estimates.iterations_per_sample = reader.integer()?,
                "samples" => estimates.samples = reader.numbers(Self::finite)?,
                "threads" => context.threads = reader.integer()?,
                "fixture" => reader.string()?.clone_into(&mut context.fixture),
                "boundary" => reader.string()?.clone_into(&mut context.boundary),
                "raw_samples" => raw_samples = reader.numbers(Self::signed_count)?,
                "bootstrap_seed" => seed = reader.integer()?,
                "outliers" => estimates.outliers = reader.outliers()?,
                _ => estimates.throughput = reader.throughput()?,
            }
            Ok(())
        })?;
        if !matches!(self.events.next_event(), Ok(None)) {
            return self.error("text after the estimates object");
        }
        if estimates.samples.is_empty() {
            return self.error("`samples` is empty");
        }
        if estimates.iterations_per_sample == 0 {
            return self.error("`iterations_per_sample` is zero");
        }
        context.work = estimates.iterations_per_sample;
        if counted {
            let checked = CountReport::from_samples(context, raw_samples, seed)?;
            if checked.estimates != estimates {
                return self.error(
                    "count statistics disagree with raw totals, fixed work or bootstrap seed",
                );
            }
            return Ok(CountReport {
                estimates,
                ..checked
            });
        }
        Ok(CountReport {
            context,
            raw_samples,
            estimates,
            seed,
        })
    }

    fn outliers(&mut self) -> Result<Outliers, EstimatesError> {
        if self.event()? != Event::BeginObject {
            return self.error("expected an outliers object");
        }
        let mut counts = [0; 4];
        self.members(
            &["low_severe", "low_mild", "high_mild", "high_severe"],
            |reader, index| {
                let count = reader.integer()?;
                let Ok(count) = usize::try_from(count) else {
                    return reader.error(format_args!("{count} outliers do not fit in memory"));
                };
                counts[index] = count;
                Ok(())
            },
        )?;
        let [low_severe, low_mild, high_mild, high_severe] = counts;
        Ok(Outliers {
            low_severe,
            low_mild,
            high_mild,
            high_severe,
        })
    }

    fn throughput(&mut self) -> Result<Option<Throughput>, EstimatesError> {
        match self.event()? {
            Event::Null => return Ok(None),
            Event::BeginObject => {}
            _ => return self.error("expected `null` or an object"),
        }
        let mut kind = "";
        let mut amount = 0;
        self.members(&["kind", "per_iteration"], |reader, index| {
            if index == 0 {
                kind = reader.string()?;
            } else {
                amount = reader.integer()?;
            }
            Ok(())
        })?;
        match kind {
            "bytes" => Ok(Some(Throughput::Bytes(amount))),
            "elements" => Ok(Some(Throughput::Elements(amount))),
            other => self.error(format_args!(
                "throughput kind `{other}`; the kinds are `bytes` and `elements`"
            )),
        }
    }

    fn json_error(&self, error: thin_rust_json::Error) -> EstimatesError {
        let offset = error.offset;
        let bytes = self.source.as_bytes();
        match error.kind {
            Kind::Work => EstimatesError(format!("string with an escape at byte {offset}")),
            // The JSON reader reports a leading zero at the following digit.
            Kind::Syntax
                if offset > 0
                    && bytes.get(offset - 1) == Some(&b'0')
                    && bytes.get(offset).is_some_and(u8::is_ascii_digit) =>
            {
                EstimatesError(format!("a malformed number at byte {offset}"))
            }
            _ => EstimatesError(error.to_string()),
        }
    }
}
