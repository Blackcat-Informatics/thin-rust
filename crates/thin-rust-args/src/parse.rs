// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The engine: walks the command line through the declared specs.
//!
//! The walk descends one subcommand at a time. Each command accepts its own arguments
//! and the global arguments of the root command, and a token that is neither an option
//! nor a subcommand name fills the next positional slot of the command being read. After
//! the walk, every value is checked against the relations its declaration states
//! (`requires`, `conflicts`, required and grouped arguments), and the declared defaults
//! fill what was not supplied. Help and version requests end the walk at once.

use std::ffi::{OsStr, OsString};

use crate::error::{UsageError, UsageKind};
use crate::help;
use crate::matches::{Matches, Occurrence, lossy};
use crate::spec::{Arg, Kind, Node, Parsed, Spec};

/// Where a parse ended without a command to run.
#[derive(Debug)]
pub enum Outcome {
    /// `--help`: the text, written to standard output.
    Help(String),
    /// `--version`: the one version line, written to standard output.
    Version(String),
    /// A command that needs a subcommand and was given no argument at all: its help text,
    /// written to standard error with status 2.
    HelpRequired(String),
    /// A usage error, written to standard error as its `Display` rendering.
    Usage(Box<UsageError>),
}

impl Outcome {
    /// The process exit status this outcome maps to: 0 for help and version, 2 for usage.
    #[must_use]
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::Help(_) | Self::Version(_) => 0,
            Self::HelpRequired(_) | Self::Usage(_) => 2,
        }
    }
}

/// The identity of the root command: its name, its version and its one-line description.
#[derive(Debug)]
pub struct Meta {
    /// The command name shown in usage lines.
    pub name: &'static str,
    /// The version line `--version` prints.
    pub version: &'static str,
    /// The one-line description shown in help.
    pub about: &'static str,
}

/// One command on the path the walk has descended.
struct Frame<'a> {
    name: &'static str,
    /// The text `--help` shows for this command.
    text: &'static str,
    spec: &'a Spec,
    /// How many positional slots of this command have been filled.
    filled: usize,
}

struct Walk<'a> {
    meta: &'a Meta,
    frames: Vec<Frame<'a>>,
    /// Each occurrence with the depth of the command that owns it. A global argument is
    /// owned by the root, whichever command it was written after.
    occurrences: Vec<(usize, Occurrence)>,
    /// Tokens read since the current command was entered.
    since_entry: usize,
    /// The position of the token being read, or `None` once the line has ended.
    at: Option<usize>,
}

/// Parses `argv` (without the program name) into the typed command `T`.
///
/// # Errors
///
/// Returns [`Outcome::Help`] for `--help` and for a subcommand-bearing command given no
/// arguments, [`Outcome::Version`] for `--version`, and [`Outcome::Usage`] for every
/// refusal of the command line.
pub fn parse<T: Node>(argv: &[OsString], meta: &Meta) -> Result<T, Outcome> {
    let tree = parse_spec(argv, meta, &T::spec())?;
    T::build(&tree).map_err(|error| Outcome::Usage(declaration(error.0)))
}

/// The refusal of a declaration, which names no command, token or usage line.
fn declaration(message: String) -> Box<UsageError> {
    Box::new(UsageError {
        kind: UsageKind::Declaration { message },
        usage: String::new(),
        index: None,
        command: String::new(),
    })
}

/// Walks `argv` through `root` and returns the parsed command tree.
///
/// # Errors
///
/// Returns the same outcomes as [`parse`]. A declaration that fails [`Spec::validate`]
/// is refused as [`UsageKind::Declaration`] before any argument is read.
pub fn parse_spec(argv: &[OsString], meta: &Meta, root: &Spec) -> Result<Parsed, Outcome> {
    root.validate()
        .map_err(|error| Outcome::Usage(declaration(error.0)))?;
    let mut walk = Walk {
        meta,
        frames: vec![Frame {
            name: meta.name,
            text: meta.about,
            spec: root,
            filled: 0,
        }],
        occurrences: Vec::new(),
        since_entry: 0,
        at: None,
    };
    walk.run(argv)?;
    walk.finish()?;
    walk.into_tree()
}

impl<'a> Walk<'a> {
    fn leaf(&self) -> &Frame<'a> {
        // The frame stack always holds the root, pushed in `parse`, and is never emptied.
        self.frames.last().unwrap_or(&self.frames[0])
    }

    fn path(&self) -> String {
        self.frames
            .iter()
            .map(|frame| frame.name)
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn usage(&self, kind: UsageKind) -> Outcome {
        let usage = help::usage_line(&self.path(), self.leaf().spec);
        Outcome::Usage(Box::new(UsageError {
            kind,
            usage,
            index: self.at,
            command: self.path(),
        }))
    }

    fn help_text(&self, long: bool) -> String {
        help::help_text(
            &self.path(),
            self.leaf().text,
            self.leaf().spec,
            &self.globals(),
            long,
        )
    }

    /// The `--help` text of the command `names` selects below the current one, as the
    /// `help` subcommand prints it.
    /// `first` is the position of `names[0]` on the command line.
    fn help_for(&mut self, names: &[OsString], first: usize) -> Result<String, Outcome> {
        let mut path = self.path();
        let mut text = self.leaf().text;
        let mut spec: &'a Spec = self.leaf().spec;
        for (offset, name) in names.iter().enumerate() {
            let found = spec.subcommands.as_ref().and_then(|variants| {
                variants
                    .iter()
                    .find(|variant| name.to_str() == Some(variant.name))
            });
            let Some(variant) = found else {
                self.at = Some(first + offset);
                return Err(self.usage(UsageKind::UnknownSubcommand { name: lossy(name) }));
            };
            path.extend([" ", variant.name]);
            text = if variant.details.is_empty() {
                variant.summary
            } else {
                variant.details
            };
            spec = &variant.spec;
        }
        let globals = self.frames[0]
            .spec
            .args
            .iter()
            .filter(|arg| arg.global && (self.frames.len() > 1 || !names.is_empty()))
            .collect::<Vec<_>>();
        Ok(help::help_text(&path, text, spec, &globals, true))
    }

    fn version_text(&self) -> String {
        let name = self
            .frames
            .iter()
            .map(|frame| frame.name)
            .collect::<Vec<_>>()
            .join("-");
        format!("{name} {}\n", self.meta.version)
    }

    /// The global arguments visible to the current command, which are those of the root.
    fn globals(&self) -> Vec<&'a Arg> {
        if self.frames.len() < 2 {
            return Vec::new();
        }
        self.frames[0]
            .spec
            .args
            .iter()
            .filter(|arg| arg.global)
            .collect()
    }

    fn run(&mut self, tokens: &[OsString]) -> Result<(), Outcome> {
        let mut index = 0;
        let mut terminated = false;
        while let Some(token) = tokens.get(index) {
            self.at = Some(index);
            index += 1;
            self.since_entry += 1;
            if terminated {
                self.positional(token, true)?;
                continue;
            }
            let Some(text) = token.to_str() else {
                if is_flag_like(token) {
                    self.opaque(token, tokens, &mut index)?;
                } else {
                    self.positional(token, false)?;
                }
                continue;
            };
            match text {
                "--" => terminated = true,
                "-h" => return Err(Outcome::Help(self.help_text(false))),
                "--help" => return Err(Outcome::Help(self.help_text(true))),
                "help" if self.names_help() => {
                    return Err(Outcome::Help(self.help_for(&tokens[index..], index)?));
                }
                "-V" | "--version" => return Err(Outcome::Version(self.version_text())),
                _ if text.starts_with("--") => self.long(text, tokens, &mut index)?,
                _ if text.starts_with('-') && text.len() > 1 => {
                    self.short(text, tokens, &mut index)?;
                }
                _ => self.positional(token, false)?,
            }
        }
        self.at = None;
        Ok(())
    }

    /// Whether the current command takes subcommands and none of them is named `help`.
    fn names_help(&self) -> bool {
        self.leaf()
            .spec
            .subcommands
            .as_ref()
            .is_some_and(|variants| variants.iter().all(|variant| variant.name != "help"))
    }

    /// Reads one long option: its owner, its value and any inline `=VALUE`.
    fn long(&mut self, text: &str, tokens: &[OsString], index: &mut usize) -> Result<(), Outcome> {
        let (name, inline) = match text.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (text, None),
        };
        let bare = name.strip_prefix("--").unwrap_or(name);
        let Some((owner, arg)) = self.find(|arg| arg.long == Some(bare)) else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: name.to_owned(),
            }));
        };
        self.take(arg, owner, inline.map(OsStr::new), tokens, index)
    }

    /// Reads an option token that is not UTF-8. Only `--name=VALUE` with such a value
    /// can name a declared option, since every declared name is UTF-8.
    fn opaque(
        &mut self,
        token: &OsStr,
        tokens: &[OsString],
        index: &mut usize,
    ) -> Result<(), Outcome> {
        let bytes = token.as_encoded_bytes();
        let split = bytes.iter().position(|byte| *byte == b'=');
        let name = split.and_then(|at| core::str::from_utf8(&bytes[..at]).ok());
        let found = name
            .and_then(|name| name.strip_prefix("--"))
            .and_then(|bare| self.find(|arg| arg.long == Some(bare)));
        // The token as written, without any `=VALUE`.
        let written = || {
            let shown = lossy(token);
            shown
                .split_once('=')
                .map_or(shown.clone(), |(name, _)| name.to_owned())
        };
        let Some((owner, arg)) = found else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: written(),
            }));
        };
        let Some(value) = after_equals(token) else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: written(),
            }));
        };
        self.take(arg, owner, Some(&value), tokens, index)
    }

    /// Reads one short option, `-x`. A value comes from the next token.
    fn short(&mut self, text: &str, tokens: &[OsString], index: &mut usize) -> Result<(), Outcome> {
        let mut letters = text.chars().skip(1);
        let found = match (letters.next(), letters.next()) {
            (Some(letter), None) => self.find(|arg| arg.short == Some(letter)),
            _ => None,
        };
        let Some((owner, arg)) = found else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: text.to_owned(),
            }));
        };
        self.take(arg, owner, None, tokens, index)
    }

    /// Stores one named option with its inline value or the value in the next token.
    fn take(
        &mut self,
        arg: &Arg,
        owner: usize,
        inline: Option<&OsStr>,
        tokens: &[OsString],
        index: &mut usize,
    ) -> Result<(), Outcome> {
        let named = self.at;
        match arg.kind {
            Kind::Switch => {
                if let Some(value) = inline {
                    return Err(self.usage(UsageKind::UnexpectedValue {
                        option: arg.display(),
                        value: lossy(value),
                    }));
                }
                self.store(arg, owner, None, named)
            }
            Kind::Optional => {
                let value = inline
                    .map(OsString::from)
                    .or_else(|| arg.missing.map(OsString::from));
                self.store(arg, owner, value, named)
            }
            Kind::Value | Kind::Multiple | Kind::Positional => {
                let mut held = named;
                let value = if let Some(value) = inline {
                    OsString::from(value)
                } else {
                    let next = tokens
                        .get(*index)
                        .filter(|next| arg.hyphen || !is_flag_like(next));
                    let Some(next) = next else {
                        return Err(self.usage(UsageKind::MissingValue {
                            option: arg.display(),
                            legal: legal_names(arg),
                        }));
                    };
                    held = Some(*index);
                    *index += 1;
                    self.since_entry += 1;
                    next.clone()
                };
                self.store(arg, owner, Some(value), held)
            }
        }
    }

    /// The command that owns the option `named` selects and its declaration: the current
    /// command first, then the root's global arguments.
    fn find(&self, named: impl Fn(&Arg) -> bool) -> Option<(usize, &'a Arg)> {
        let depth = self.frames.len() - 1;
        let spec = self.leaf().spec;
        if let Some(arg) = spec.args.iter().find(|arg| named(arg)) {
            return Some((depth, arg));
        }
        self.frames[0]
            .spec
            .args
            .iter()
            .find(|arg| arg.global && named(arg))
            .map(|arg| (0, arg))
    }

    /// Reads a token that is not an option: a subcommand name or the next positional value.
    /// A `literal` token follows `--` and never names a subcommand.
    fn positional(&mut self, token: &OsString, literal: bool) -> Result<(), Outcome> {
        let depth = self.frames.len() - 1;
        let spec: &'a Spec = self.frames[depth].spec;
        if let Some(variants) = &spec.subcommands {
            if literal {
                return Err(self.usage(UsageKind::UnknownArgument {
                    argument: lossy(token),
                }));
            }
            let name = token.to_str().unwrap_or("");
            let Some(variant) = variants.iter().find(|variant| variant.name == name) else {
                return Err(self.usage(UsageKind::UnknownSubcommand { name: lossy(token) }));
            };
            self.frames.push(Frame {
                name: variant.name,
                text: if variant.details.is_empty() {
                    variant.summary
                } else {
                    variant.details
                },
                spec: &variant.spec,
                filled: 0,
            });
            self.since_entry = 0;
            return Ok(());
        }
        let slots: Vec<&'a Arg> = spec
            .args
            .iter()
            .filter(|arg| arg.kind == Kind::Positional)
            .collect();
        let filled = self.frames[depth].filled;
        let Some(arg) = slots.get(filled) else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: lossy(token),
            }));
        };
        if !arg.many {
            self.frames[depth].filled += 1;
        }
        self.store(arg, depth, Some(token.clone()), self.at)
    }

    /// Records one occurrence after checking its value and the repetition rule. `held` is
    /// the position of the token that holds the value.
    fn store(
        &mut self,
        arg: &Arg,
        owner: usize,
        value: Option<OsString>,
        held: Option<usize>,
    ) -> Result<(), Outcome> {
        let named = self.at;
        self.at = held;
        if let Some(value) = &value {
            match value.to_str() {
                None if arg.text => {
                    return Err(self.usage(UsageKind::InvalidUtf8 {
                        option: arg.display(),
                    }));
                }
                None => {}
                Some(text) => {
                    if let Some(Err(reason)) = arg.check.map(|check| check(text)) {
                        return Err(self.usage(UsageKind::InvalidValue {
                            option: arg.display(),
                            value: text.to_owned(),
                            reason,
                            legal: legal_names(arg),
                        }));
                    }
                }
            }
        }
        self.at = named;
        let repeatable = arg.kind == Kind::Multiple || arg.kind == Kind::Positional;
        let earlier = self
            .occurrences
            .iter()
            .find(|(owned, occurrence)| *owned == owner && occurrence.id == arg.id)
            .map(|(_, occurrence)| occurrence.index.unwrap_or_default());
        if let Some(first) = earlier
            && !repeatable
        {
            return Err(self.usage(UsageKind::Repeated {
                option: arg.display(),
                first,
            }));
        }
        self.occurrences.push((
            owner,
            Occurrence {
                id: arg.id,
                value,
                index: named,
            },
        ));
        Ok(())
    }

    /// Ends the walk: requires a subcommand where one is declared, checks the relations
    /// among the supplied arguments, and fills the declared defaults.
    fn finish(&mut self) -> Result<(), Outcome> {
        let leaf = self.leaf();
        if let Some(variants) = &leaf.spec.subcommands {
            if self.since_entry == 0 {
                let summary = self.leaf().text;
                return Err(Outcome::HelpRequired(help::help_text(
                    &self.path(),
                    summary,
                    self.leaf().spec,
                    &self.globals(),
                    false,
                )));
            }
            let subcommands = variants
                .iter()
                .map(|variant| variant.name.to_owned())
                .collect();
            return Err(self.usage(UsageKind::MissingSubcommand {
                command: leaf.name.to_owned(),
                subcommands,
            }));
        }
        let present: Vec<(usize, &str)> = self
            .occurrences
            .iter()
            .map(|(owner, occurrence)| (*owner, occurrence.id))
            .collect();
        if let Err(kind) = validate(&self.frames, &present) {
            return Err(self.usage(kind));
        }
        let frames = &self.frames;
        let occurrences = &mut self.occurrences;
        for (depth, frame) in frames.iter().enumerate() {
            for arg in &frame.spec.args {
                let Some(default) = arg.default else {
                    continue;
                };
                let supplied = occurrences
                    .iter()
                    .any(|(owned, occurrence)| *owned == depth && occurrence.id == arg.id);
                if !supplied {
                    occurrences.push((
                        depth,
                        Occurrence {
                            id: arg.id,
                            value: Some(OsString::from(default)),
                            index: None,
                        },
                    ));
                }
            }
        }
        Ok(())
    }

    /// Distributes the occurrences to the commands that own them and builds the tree.
    fn into_tree(self) -> Result<Parsed, Outcome> {
        let mut buckets: Vec<Vec<Occurrence>> = self.frames.iter().map(|_| Vec::new()).collect();
        for (depth, occurrence) in self.occurrences {
            if let Some(bucket) = buckets.get_mut(depth) {
                bucket.push(occurrence);
            }
        }
        let mut tree: Option<Parsed> = None;
        for (frame, bucket) in self.frames.iter().zip(buckets).rev() {
            tree = Some(Parsed {
                name: frame.name,
                matches: Matches::new(bucket),
                sub: tree.take().map(Box::new),
            });
        }
        tree.ok_or_else(|| Outcome::Usage(declaration("no command was parsed".to_owned())))
    }
}

/// The legal values of `arg`, empty when it is not a closed set.
fn legal_names(arg: &Arg) -> Vec<String> {
    (arg.possible)()
        .into_iter()
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// The part of `token` after its first `=`, in the native encoding. `None` when there is
/// no `=`, or on a platform that gives no safe way to split a native string.
#[cfg(unix)]
fn after_equals(token: &OsStr) -> Option<OsString> {
    use std::os::unix::ffi::OsStrExt;

    let bytes = token.as_bytes();
    let at = bytes.iter().position(|byte| *byte == b'=')?;
    Some(OsStr::from_bytes(&bytes[at + 1..]).to_owned())
}

#[cfg(windows)]
fn after_equals(token: &OsStr) -> Option<OsString> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let units: Vec<u16> = token.encode_wide().collect();
    let at = units.iter().position(|unit| *unit == u16::from(b'='))?;
    Some(OsString::from_wide(&units[at + 1..]))
}

#[cfg(not(any(unix, windows)))]
fn after_equals(_: &OsStr) -> Option<OsString> {
    None
}

/// Whether `token` is written as an option: a hyphen and at least one more byte.
fn is_flag_like(token: &OsStr) -> bool {
    let bytes = token.as_encoded_bytes();
    bytes.len() > 1 && bytes[0] == b'-'
}

/// The depth of the command that declares `id`, as a relation written at `depth` names
/// it: that command itself, or else the first command from the root that declares it.
fn declared_at(frames: &[Frame<'_>], depth: usize, id: &str) -> Option<usize> {
    let declares = |frame: &Frame<'_>| frame.spec.args.iter().any(|arg| arg.id == id);
    if frames.get(depth).is_some_and(declares) {
        return Some(depth);
    }
    frames.iter().position(declares)
}

/// Checks the relations among the supplied arguments, returning the first refusal. An
/// identifier belongs to the command that declares it, so equal identifiers in two
/// commands on the path stay apart.
fn validate(frames: &[Frame<'_>], present: &[(usize, &str)]) -> Result<(), UsageKind> {
    let supplied = |depth: usize, id: &str| {
        declared_at(frames, depth, id).is_some_and(|owner| present.contains(&(owner, id)))
    };
    let display_of = |depth: usize, id: &str| {
        declared_at(frames, depth, id)
            .and_then(|owner| frames[owner].spec.args.iter().find(|arg| arg.id == id))
            .map_or_else(|| id.to_owned(), Arg::display)
    };
    for (depth, frame) in frames.iter().enumerate() {
        for arg in &frame.spec.args {
            if !present.contains(&(depth, arg.id)) {
                continue;
            }
            for conflicting in arg.conflicts {
                if supplied(depth, conflicting) {
                    return Err(UsageKind::Conflicts {
                        option: arg.display(),
                        other: display_of(depth, conflicting),
                    });
                }
            }
        }
        for group in &frame.spec.groups {
            let mut members = group.ids.iter().filter(|id| supplied(depth, id));
            if let (Some(first), Some(second)) = (members.next(), members.next()) {
                return Err(UsageKind::Conflicts {
                    option: display_of(depth, first),
                    other: display_of(depth, second),
                });
            }
        }
    }
    for (depth, frame) in frames.iter().enumerate() {
        for arg in &frame.spec.args {
            if !present.contains(&(depth, arg.id)) {
                continue;
            }
            for required in arg.requires {
                if !supplied(depth, required) {
                    return Err(UsageKind::Requires {
                        option: arg.display(),
                        needs: display_of(depth, required),
                    });
                }
            }
        }
    }
    let mut missing = Vec::new();
    for (depth, frame) in frames.iter().enumerate() {
        for arg in &frame.spec.args {
            let needed = arg.required
                || arg
                    .required_unless
                    .is_some_and(|other| !supplied(depth, other));
            if needed && !present.contains(&(depth, arg.id)) {
                missing.push(arg.display());
            }
        }
    }
    for (depth, frame) in frames.iter().enumerate() {
        for group in &frame.spec.groups {
            if group.required && !group.ids.iter().any(|id| supplied(depth, id)) {
                let choices: Vec<String> =
                    group.ids.iter().map(|id| display_of(depth, id)).collect();
                missing.push(format!("<{}>", choices.join("|")));
            }
        }
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(UsageKind::MissingRequired { options: missing })
    }
}
