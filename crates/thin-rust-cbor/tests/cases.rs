// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every recorded case, natively and on WebAssembly.
//!
//! `cases.jsonl` and `keys.jsonl` hold one document on each line with the
//! events, refusals and rewrites that RFC 8949 and the contract give for it.
//! Each line is one named test, and its name carries the source of the answer:
//!
//! From the repository root:
//!
//! ```text
//! CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node $PWD/tools/wasm-test-runner.mjs" \
//!     cargo test -p thin-rust-cbor --target wasm32-unknown-unknown --test cases
//! ```

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::process::ExitCode;

use thin_rust_cbor::{
    Error, Event, Limits, Located, Options, Profile, Reader, Writer, encode, validate,
};
use thin_rust_json as json;
use thin_rust_testkit::harness::{self, Trial};

const FILES: [(&str, &str, usize); 2] = [
    ("cases", include_str!("cases.jsonl"), 308),
    ("keys", include_str!("keys.jsonl"), 54),
];

type Outcome<T = ()> = Result<T, String>;

/// A value of the case files.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Null,
    Bool(bool),
    Number(usize),
    Text(String),
    List(Vec<Self>),
    Record(BTreeMap<String, Self>),
}

fn next<'a>(reader: &mut json::Reader<'a>) -> Outcome<json::Event<'a>> {
    match reader.next_event() {
        Ok(Some(event)) => Ok(event),
        other => Err(format!("a value was cut short: {other:?}")),
    }
}

impl Value {
    fn parse(text: &str) -> Outcome<Self> {
        let refused = |error: json::Error| error.to_string();
        let mut reader = json::Reader::text(text, json::Limits::default()).map_err(refused)?;
        let first = next(&mut reader)?;
        let value = Self::rest(first, &mut reader)?;
        reader.finish().map_err(refused)?;
        Ok(value)
    }

    /// Read the value that `event` begins.
    fn rest(event: json::Event<'_>, reader: &mut json::Reader<'_>) -> Outcome<Self> {
        Ok(match event {
            json::Event::Null => Self::Null,
            json::Event::Bool(value) => Self::Bool(value),
            json::Event::Number(digits) => Self::Number(
                digits
                    .parse()
                    .map_err(|error| format!("{digits}: {error}"))?,
            ),
            json::Event::String(text) => Self::Text(text.into_owned()),
            json::Event::BeginArray => {
                let mut list = Vec::new();
                loop {
                    match next(reader)? {
                        json::Event::EndArray => break Self::List(list),
                        event => list.push(Self::rest(event, reader)?),
                    }
                }
            }
            json::Event::BeginObject => {
                let mut record = BTreeMap::new();
                loop {
                    match next(reader)? {
                        json::Event::EndObject => break Self::Record(record),
                        json::Event::Key(key) => {
                            let event = next(reader)?;
                            record.insert(key.into_owned(), Self::rest(event, reader)?);
                        }
                        other => return Err(format!("{other:?} is no key")),
                    }
                }
            }
            other => return Err(format!("{other:?} begins no value")),
        })
    }

    fn get(&self, name: &str) -> &Self {
        match self {
            Self::Record(record) => record.get(name).unwrap_or(&Self::Null),
            _ => &Self::Null,
        }
    }

    fn text(&self) -> Outcome<&str> {
        match self {
            Self::Text(text) => Ok(text),
            other => Err(format!("expected text, found {other:?}")),
        }
    }

    fn list(&self) -> Outcome<&[Self]> {
        match self {
            Self::List(list) => Ok(list),
            other => Err(format!("expected a list, found {other:?}")),
        }
    }

    /// The recorded refusal in the notation of [`shown`], or `null`.
    fn refusal(&self) -> Outcome<String> {
        match (self, self.get("offset")) {
            (Self::Null, _) => Ok("null".to_owned()),
            (_, Self::Number(offset)) => Ok(format!("{} {offset}", self.get("kind").text()?)),
            other => Err(format!("expected a refusal, found {other:?}")),
        }
    }

    /// A recorded rewrite: its bytes in hexadecimal, a refusal or `null`.
    fn rewrite(&self) -> Outcome<String> {
        match self {
            Self::Text(hex) => Ok(hex.clone()),
            other => other.refusal(),
        }
    }

    fn limits(&self) -> Limits {
        let or = |name, default| match self.get(name) {
            Self::Number(limit) => *limit,
            _ => default,
        };
        let usual = Limits::default();
        Limits {
            input: or("input", usual.input),
            output: or("output", usual.output),
            depth: or("depth", usual.depth),
            work: or("work", usual.work),
        }
    }
}

fn shown(error: Error) -> String {
    format!("{:?} {}", error.kind, error.offset)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _written = write!(text, "{byte:02x}");
        text
    })
}

fn unhex(text: &str) -> Outcome<Vec<u8>> {
    let bytes = thin_rust_hex::decoded_bytes(text).map_err(|error| format!("{text}: {error}"))?;
    Ok(bytes.collect())
}

/// Whether an event is the one that the notation of the case files names.
fn is_named(event: &Event<'_>, name: &str) -> Outcome<bool> {
    Ok(name
        == match *event {
            Event::Text(text) => {
                let quoted = name.strip_prefix("text ");
                return match quoted.filter(|quoted| quoted.starts_with('"')) {
                    Some(quoted) => Ok(Value::parse(quoted)?.text()? == text),
                    None => Ok(false),
                };
            }
            Event::Unsigned(n) => format!("uint {n}"),
            Event::Negative(n) => format!("nint {}", -1 - i128::from(n)),
            Event::Bytes(bytes) => format!("bytes h'{}'", hex(bytes)),
            Event::BeginBytes => "bytes begin indefinite".to_owned(),
            Event::BeginText => "text begin indefinite".to_owned(),
            Event::BeginArray(Some(n)) => format!("array {n}"),
            Event::BeginArray(None) => "array begin indefinite".to_owned(),
            Event::BeginMap(Some(n)) => format!("map {n}"),
            Event::BeginMap(None) => "map begin indefinite".to_owned(),
            Event::End => "end".to_owned(),
            Event::Tag(n) => format!("tag {n}"),
            Event::Bool(value) => value.to_string(),
            Event::Null => "null".to_owned(),
            Event::Undefined => "undefined".to_owned(),
            Event::Simple(n) => format!("simple {n}"),
            Event::Float(value) => format!("float 0x{:016x}", value.to_bits()),
        })
}

fn same<T: PartialEq + std::fmt::Debug>(what: &str, found: &T, wanted: &T) -> Outcome {
    if found == wanted {
        return Ok(());
    }
    Err(format!("{what}: found {found:?}, wanted {wanted:?}"))
}

fn same_events(what: &str, found: &[Located<'_>], wanted: &Value) -> Outcome {
    let wanted = wanted.list()?;
    let mut equal = found.len() == wanted.len();
    for (located, name) in found.iter().zip(wanted) {
        equal &= is_named(&located.event, name.text()?)?;
    }
    if equal {
        return Ok(());
    }
    let found: Vec<_> = found.iter().map(|located| located.event).collect();
    Err(format!("{what}: found {found:?}, wanted {wanted:?}"))
}

fn events<'a>(located: &[Located<'a>]) -> Vec<Event<'a>> {
    located.iter().map(|located| located.event).collect()
}

/// What a reader delivers up to its end.
struct Read<'a> {
    located: Vec<Located<'a>>,
    end: Result<usize, Error>,
    validity: Option<Result<(), Error>>,
}

impl Read<'_> {
    fn error(&self) -> String {
        self.end.err().map_or_else(|| "null".to_owned(), shown)
    }
}

/// One line of a case file.
struct Case {
    record: Value,
    input: Vec<u8>,
    limits: Limits,
    start: Option<usize>,
}

impl Case {
    fn new(line: &str) -> Outcome<Self> {
        let record = Value::parse(line)?;
        Ok(Self {
            input: unhex(record.get("input").text()?)?,
            limits: record.get("limits").limits(),
            start: match record.get("start") {
                Value::Number(start) => Some(*start),
                _ => None,
            },
            record,
        })
    }

    /// The answer's origin and what the case shows.
    fn name(&self) -> String {
        let record = &self.record;
        let source = match record.get("source") {
            Value::List(list) => list
                .iter()
                .filter_map(|source| source.text().ok())
                .collect::<Vec<_>>()
                .join("; "),
            source => source.text().unwrap_or("no source").to_owned(),
        };
        let note = record.get("note").text();
        let note = note.or_else(|_absent| record.get("reason").text());
        format!("{} [{source}]", note.unwrap_or("no note"))
    }

    fn reader<'a>(&self, input: &'a [u8], options: Options) -> Result<Reader<'a>, Error> {
        match self.start {
            Some(start) => Ok(Reader::item(input, start, options)),
            None => Reader::new(input, options),
        }
    }

    fn read<'a>(&self, input: &'a [u8], profile: Profile) -> Outcome<Read<'a>> {
        let limits = self.limits;
        let mut located = Vec::new();
        let mut reader = match self.reader(input, Options { profile, limits }) {
            Ok(reader) => reader,
            Err(error) => {
                return Ok(Read {
                    located,
                    end: Err(error),
                    validity: None,
                });
            }
        };
        let end = loop {
            match reader.next_located() {
                Ok(Some(event)) => located.push(event),
                Ok(None) => break Ok(reader.position()),
                Err(error) => break Err(error),
            }
        };
        let again = reader.next_located();
        same("the end repeats", &again, &end.map(|_at| None))?;
        let validity = reader.validity();
        let finished = self
            .reader(input, Options { profile, limits })
            .and_then(Reader::finish_item);
        let confirmed = match validity {
            Some(Err(error)) => Err(error),
            _ => end,
        };
        same("the item finished", &finished, &confirmed)?;
        Ok(Read {
            located,
            end,
            validity,
        })
    }

    fn check(&self) -> Outcome {
        let record = &self.record;
        let general = self.read(&self.input, Profile::General)?;
        same_events("general events", &general.located, record.get("events"))?;
        let refusal = record.get("error").refusal()?;
        same("general refusal", &general.error(), &refusal)?;
        if let (Value::Number(next), Ok(end)) = (record.get("next"), general.end) {
            same("next item", &end, next)?;
        }
        self.check_deterministic(&general)?;
        self.check_structural(&general)?;
        self.check_rewrites(&general)?;
        if general.end.is_ok() {
            for profile in [Profile::General, Profile::Structural] {
                self.check_prefixes(profile, &general)?;
            }
        }
        if let Value::Bool(refused) = record.get("must_refuse") {
            let duplicate = refusal.starts_with("Duplicate ");
            same("refused as a duplicate", &duplicate, refused)?;
            same(
                "keys_equal",
                record.get("keys_equal"),
                &Value::Bool(duplicate),
            )?;
        }
        Ok(())
    }

    fn check_deterministic(&self, general: &Read<'_>) -> Outcome {
        let read = self.read(&self.input, Profile::Deterministic)?;
        let wanted = match self.record.get("deterministic") {
            Value::Text(accepted) if accepted == "accepted" => "null".to_owned(),
            other => other.refusal()?,
        };
        same("deterministic refusal", &read.error(), &wanted)?;
        let shared = read.located.len().min(general.located.len());
        same(
            "deterministic events",
            &&read.located[..],
            &&general.located[..shared],
        )?;
        if read.end.is_ok() {
            same("deterministic length", &shared, &general.located.len())?;
            self.check_prefixes(Profile::Deterministic, &read)?;
        }
        Ok(())
    }

    fn check_structural(&self, general: &Read<'_>) -> Outcome {
        let read = self.read(&self.input, Profile::Structural)?;
        let recorded = self.record.get("structural");
        if *recorded == Value::Null {
            same("structural events", &read.located, &general.located)?;
            same("structural end", &read.end, &general.end)?;
            same(
                "verdict",
                &read.validity,
                &general.end.ok().map(|_at| Ok(())),
            )?;
        } else {
            same_events("structural events", &read.located, recorded.get("events"))?;
            same(
                "structural end",
                &read.error(),
                &recorded.get("end").refusal()?,
            )?;
            let verdict = match read.validity {
                Some(Err(error)) => shown(error),
                _ => "null".to_owned(),
            };
            same("verdict", &verdict, &recorded.get("verdict").refusal()?)?;
            let written = if read.end.is_ok() {
                self.rewrite(&events(&read.located), Profile::Structural)
            } else {
                "null".to_owned()
            };
            same(
                "structural rewrite",
                &written,
                &recorded.get("rewrite").rewrite()?,
            )?;
        }
        let Ok(end) = read.end else { return Ok(()) };
        if let Value::List(wanted) = self.record.get("located") {
            let found = read.located.iter().map(|located| {
                Value::List(vec![
                    Value::Number(located.start),
                    Value::Number(located.end),
                    Value::Text(format!("{:?}", located.width)),
                ])
            });
            same("located", &found.collect(), wanted)?;
        }
        // Widths reproduce the input exactly.
        let mut exact = Vec::new();
        let profile = Profile::Structural;
        let limits = Limits::default();
        let mut writer = Writer::new(&mut exact, Options { profile, limits });
        for located in &read.located {
            let written = writer.event_as(&located.event, located.width);
            written.map_err(|error| format!("exact rewrite: {error}"))?;
        }
        writer.finish().map_err(|error| error.to_string())?;
        let item = &self.input[self.start.unwrap_or(0)..end];
        same("exact rewrite", &hex(&exact), &hex(item))?;
        if let Value::Text(recorded) = self.record.get("exact_rewrite") {
            same("recorded exact rewrite", &hex(&exact), recorded)?;
        }
        Ok(())
    }

    fn rewrite(&self, events: &[Event<'_>], profile: Profile) -> String {
        let limits = self.record.get("writer_limits").limits();
        encode(events, Options { profile, limits }).map_or_else(shown, |bytes| hex(&bytes))
    }

    fn check_rewrites(&self, general: &Read<'_>) -> Outcome {
        let record = &self.record;
        let wanted = record.get("general_rewrite").rewrite()?;
        let sorted = record.get("deterministic_rewrite").rewrite()?;
        let Ok(end) = general.end else {
            same("general rewrite", &"null".to_owned(), &wanted)?;
            return same("deterministic rewrite", &"null".to_owned(), &sorted);
        };
        let events = events(&general.located);
        same(
            "general rewrite",
            &self.rewrite(&events, Profile::General),
            &wanted,
        )?;
        let deterministic = self.rewrite(&events, Profile::Deterministic);
        same("deterministic rewrite", &deterministic, &sorted)?;
        if let Value::Text(rewrite) = record.get("general_rewrite") {
            let bytes = unhex(rewrite)?;
            let again = Reader::new(&bytes, Options::default())
                .and_then(|mut reader| {
                    let mut again = Vec::new();
                    while let Some(event) = reader.next_event()? {
                        again.push(event);
                    }
                    Ok(again)
                })
                .map_err(|error| format!("the general rewrite: {error}"))?;
            same("events of the general rewrite", &again, &events)?;
        }
        if let Value::Text(rewrite) = record.get("deterministic_rewrite") {
            let options = Options {
                profile: Profile::Deterministic,
                limits: Limits::default(),
            };
            let bytes = unhex(rewrite)?;
            same(
                "the deterministic rewrite",
                &validate(&bytes, options),
                &Ok(()),
            )?;
            let item = &self.input[self.start.unwrap_or(0)..end];
            let fixed = validate(item, options).is_ok();
            same("a fixed point of the rewrite", &(bytes == item), &fixed)?;
        }
        Ok(())
    }

    /// No proper prefix of an accepted item is an item.
    fn check_prefixes(&self, profile: Profile, whole: &Read<'_>) -> Outcome {
        let end = whole.end.map_err(shown)?;
        for len in self.start.unwrap_or(0)..end {
            let read = self.read(&self.input[..len], profile)?;
            let what = format!("{profile:?} prefix of {len} bytes");
            same(&what, &read.error(), &format!("Truncated {len}"))?;
            let shared = read.located.len();
            same(&what, &&read.located[..], &&whole.located[..shared])?;
        }
        Ok(())
    }
}

fn main() -> ExitCode {
    let mut trials = Vec::new();
    for (file, text, count) in FILES {
        trials.push(Trial::test(format!("{file}_are_complete"), move || {
            same("lines", &text.lines().count(), &count).map_err(Into::into)
        }));
        for (at, line) in text.lines().enumerate() {
            let line_number = at + 1;
            let case = Case::new(line);
            let name = case.as_ref().map_or_else(Clone::clone, Case::name);
            trials.push(Trial::test(
                format!("{file}:{line_number} {name}"),
                move || {
                    let case = case.as_ref().map_err(Clone::clone)?;
                    case.check().map_err(Into::into)
                },
            ));
        }
    }
    harness::main(trials)
}
