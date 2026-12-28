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

use core::num::NonZeroUsize;
use std::borrow::Cow;
use std::ffi::{OsStr, OsString};

use crate::error::{UsageError, UsageKind};
use crate::help;
use crate::matches::{ArgError, Matches, Occurrence, lossy};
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

/// One native argument, borrowed wherever the platform permits.
#[derive(Debug)]
pub struct BorrowedOccurrence<'v> {
    /// The argument identifier in its declaring command.
    pub id: &'static str,
    /// The supplied or default value. Bare options and switches have none.
    pub value: Option<Cow<'v, OsStr>>,
    /// The index of the naming token, or none for a default.
    pub index: Option<usize>,
}

impl From<BorrowedOccurrence<'_>> for Occurrence {
    fn from(entry: BorrowedOccurrence<'_>) -> Self {
        Self {
            id: entry.id,
            index: entry.index,
            value: entry.value.map(Cow::into_owned),
        }
    }
}

/// A command tree borrowing native values from the argument list.
#[derive(Debug)]
pub struct BorrowedParsed<'v> {
    /// The name of this command.
    pub name: &'static str,
    /// Supplied occurrences in order, then defaults in declaration order.
    pub occurrences: Vec<BorrowedOccurrence<'v>>,
    /// The selected subcommand.
    pub sub: Option<Box<Self>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key<'a> {
    Id(&'a str),
    Long(&'a str),
    Short(char),
}

impl Key<'_> {
    fn matches(self, arg: &Arg) -> bool {
        match self {
            Self::Id(id) => arg.id == id,
            Self::Long(name) => arg.long == Some(name),
            Self::Short(letter) => arg.short == Some(letter),
        }
    }
}

#[derive(Debug)]
struct Index {
    keys: Vec<(Key<'static>, usize)>,
    children: Vec<Self>,
}

impl Index {
    fn new(spec: &Spec) -> Self {
        let count = spec
            .args
            .iter()
            .map(|arg| 1 + usize::from(arg.long.is_some()) + usize::from(arg.short.is_some()))
            .sum();
        let mut keys = Vec::with_capacity(count);
        for (i, arg) in spec.args.iter().enumerate() {
            keys.push((Key::Id(arg.id), i));
            if let Some(name) = arg.long {
                keys.push((Key::Long(name), i));
            }
            if let Some(short) = arg.short {
                keys.push((Key::Short(short), i));
            }
        }
        keys.sort_unstable_by_key(|entry| entry.0);
        let children = spec
            .subcommands
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|v| Self::new(&v.spec))
            .collect();
        Self { keys, children }
    }
}

/// A validated declaration with an index of identifiers and option names.
/// It borrows the declaration immutably. Value checks and choices remain live.
#[derive(Debug)]
pub struct PreparedSpec<'a> {
    root: &'a Spec,
    index: Index,
}

impl Spec {
    /// Validate and index this command tree for repeated parsing.
    ///
    /// # Errors
    /// Returns the first declaration failure from [`Self::validate`].
    pub fn prepare(&self) -> Result<PreparedSpec<'_>, ArgError> {
        self.validate()?;
        Ok(PreparedSpec {
            root: self,
            index: Index::new(self),
        })
    }
}

impl PreparedSpec<'_> {
    /// Parse into an owned tree without revalidating the declaration.
    ///
    /// # Errors
    /// Returns help, version or a usage refusal as in [`parse_spec`].
    pub fn parse(&self, argv: &[OsString], meta: &Meta) -> Result<Parsed, Outcome> {
        parse_owned(argv, meta, self.root, Some(&self.index))
    }

    /// Parse while borrowing native values from `argv` and static defaults.
    /// An attached non-Unicode value on Windows needs owned storage.
    ///
    /// # Errors
    /// Returns help, version or a usage refusal as in [`parse_spec`].
    pub fn parse_borrowed<'v>(
        &self,
        argv: &'v [OsString],
        meta: &Meta,
    ) -> Result<BorrowedParsed<'v>, Outcome> {
        walk(
            argv,
            meta,
            self.root,
            Some(&self.index),
            BorrowedOccurrence::capture,
            |name, occurrences, sub| BorrowedParsed {
                name,
                occurrences,
                sub,
            },
        )
    }

    /// Create reusable storage for parses against this declaration.
    #[must_use]
    pub const fn workspace(&self) -> ParseWorkspace<'_> {
        ParseWorkspace {
            root: self.root,
            index: &self.index,
            frames: Vec::new(),
        }
    }

    /// Append root help to `out`. Pass true for long help and false for short.
    pub fn help_into(&self, meta: &Meta, long: bool, out: &mut String) {
        help::help_into(out, meta.name, meta.about, self.root, &[], long);
    }
}

// The walk checks the value once. A workspace records where to borrow it
// again so that a later parse can use an unrelated argument list.
enum Input<'v> {
    Bare,
    Static(&'static str),
    Token(usize, &'v OsStr),
    Attached(Cow<'v, OsStr>),
}

impl Input<'_> {
    fn value(&self) -> Option<&OsStr> {
        match self {
            Self::Bare => None,
            Self::Static(value) => Some(OsStr::new(value)),
            Self::Token(_, value) => Some(value),
            Self::Attached(value) => Some(value),
        }
    }
}

impl<'v> BorrowedOccurrence<'v> {
    fn capture(id: &'static str, index: Option<usize>, input: Input<'v>) -> Self {
        let value = match input {
            Input::Bare => None,
            Input::Static(value) => Some(Cow::Borrowed(OsStr::new(value))),
            Input::Token(_, value) => Some(Cow::Borrowed(value)),
            Input::Attached(value) => Some(value),
        };
        Self { id, value, index }
    }
}

#[derive(Debug)]
enum Source {
    Bare,
    Static(&'static str),
    Token(usize),
    Attached,
    Native(OsString),
}

#[derive(Debug)]
struct Saved {
    id: &'static str,
    index: Option<usize>,
    source: Source,
}

impl Saved {
    fn capture(id: &'static str, index: Option<usize>, input: Input<'_>) -> Self {
        let source = match input {
            Input::Bare => Source::Bare,
            Input::Static(value) => Source::Static(value),
            Input::Token(i, _) => Source::Token(i),
            Input::Attached(Cow::Borrowed(_)) => Source::Attached,
            Input::Attached(Cow::Owned(value)) => Source::Native(value),
        };
        Self { id, index, source }
    }

    fn borrow<'v>(&'v self, argv: &'v [OsString]) -> BorrowedOccurrence<'v> {
        let value = match &self.source {
            Source::Bare => None,
            Source::Static(value) => Some(Cow::Borrowed(OsStr::new(value))),
            Source::Token(i) => Some(Cow::Borrowed(argv[*i].as_os_str())),
            Source::Attached => Some({
                let Some(i) = self.index else {
                    unreachable!("attached values have a naming token")
                };
                let token = &argv[i];
                if let Some(text) = token.to_str() {
                    let Some((_, value)) = text.split_once('=') else {
                        unreachable!("attached value follows equals")
                    };
                    Cow::Borrowed(OsStr::new(value))
                } else {
                    let Some(value) = after_equals(token) else {
                        unreachable!("native value was split during the walk")
                    };
                    value
                }
            }),
            Source::Native(value) => Some(Cow::Borrowed(value.as_os_str())),
        };
        BorrowedOccurrence {
            id: self.id,
            index: self.index,
            value,
        }
    }
}

/// Reusable command and occurrence storage bound to a prepared declaration.
/// No reference to a previous argument list survives a parse.
#[derive(Debug)]
pub struct ParseWorkspace<'s> {
    root: &'s Spec,
    index: &'s Index,
    frames: Vec<Frame<'s, Saved>>,
}

impl ParseWorkspace<'_> {
    /// Parse into this workspace. A view borrows both the workspace and the
    /// input. Repeated successful parses reuse capacity at each command depth.
    /// Checks can allocate, as can attached non-Unicode values on Windows.
    ///
    /// # Errors
    /// Returns help, version or a usage refusal as in [`parse_spec`]. The
    /// workspace remains usable after every outcome.
    pub fn parse<'v>(
        &'v mut self,
        argv: &'v [OsString],
        meta: &Meta,
    ) -> Result<ParsedView<'v>, Outcome> {
        let mut walk = Walk::new(
            meta,
            self.root,
            Some(self.index),
            &mut self.frames,
            Saved::capture,
        );
        walk.run(argv)?;
        walk.finish()?;
        let depth = walk.depth;
        Ok(ParsedView {
            argv,
            frames: &self.frames[..depth],
        })
    }

    /// Discard results and owned native values while retaining buffer capacity.
    pub fn clear(&mut self) {
        for frame in &mut self.frames {
            frame.occurrences.clear();
            frame.first.clear();
            frame.cursor = 0;
        }
    }

    /// Free all parse buffers. The workspace stays bound to the declaration.
    pub fn release(&mut self) {
        self.frames = Vec::new();
    }
}

/// One command and its selected descendants in a [`ParseWorkspace`].
#[derive(Clone, Copy, Debug)]
pub struct ParsedView<'v> {
    argv: &'v [OsString],
    frames: &'v [Frame<'v, Saved>],
}

impl<'v> ParsedView<'v> {
    /// Return the command name.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.frames[0].name
    }

    /// Borrow supplied occurrences in order, then defaults in declaration order.
    pub fn occurrences(
        self,
    ) -> impl ExactSizeIterator<Item = BorrowedOccurrence<'v>> + DoubleEndedIterator {
        self.frames[0]
            .occurrences
            .iter()
            .map(move |entry| entry.borrow(self.argv))
    }

    /// Return the selected child, if any.
    #[must_use]
    pub fn subcommand(self) -> Option<Self> {
        (self.frames.len() > 1).then(|| Self {
            argv: self.argv,
            frames: &self.frames[1..],
        })
    }
}

#[derive(Debug)]
struct Frame<'a, O> {
    name: &'static str,
    text: &'static str,
    spec: &'a Spec,
    index: Option<&'a Index>,
    cursor: usize,
    // A one-based token index fits in one word, including absence.
    first: Vec<Option<NonZeroUsize>>,
    occurrences: Vec<O>,
}

impl<O> Frame<'_, O> {
    fn locate(&self, key: Key<'_>) -> Option<usize> {
        if let Some(index) = self.index {
            let pos = index
                .keys
                .binary_search_by(|entry| entry.0.cmp(&key))
                .ok()?;
            Some(index.keys[pos].1)
        } else {
            self.spec.args.iter().position(|arg| key.matches(arg))
        }
    }
}

type Capture<'v, O> = fn(&'static str, Option<usize>, Input<'v>) -> O;

struct Walk<'w, 'a, 'v, O> {
    version: &'static str,
    frames: &'w mut Vec<Frame<'a, O>>,
    depth: usize,
    capture: Capture<'v, O>,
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
    parse_owned(argv, meta, root, None)
}

fn parse_owned(
    argv: &[OsString],
    meta: &Meta,
    root: &Spec,
    index: Option<&Index>,
) -> Result<Parsed, Outcome> {
    walk(
        argv,
        meta,
        root,
        index,
        |id, index, input| BorrowedOccurrence::capture(id, index, input).into(),
        |name, entries, sub| Parsed {
            name,
            matches: Matches::new(entries),
            sub,
        },
    )
}

fn walk<'v, O, T>(
    argv: &'v [OsString],
    meta: &Meta,
    root: &Spec,
    index: Option<&Index>,
    capture: Capture<'v, O>,
    node: impl Fn(&'static str, Vec<O>, Option<Box<T>>) -> T,
) -> Result<T, Outcome> {
    let mut frames = Vec::with_capacity(1);
    let mut walk = Walk::new(meta, root, index, &mut frames, capture);
    walk.run(argv)?;
    walk.finish()?;
    let mut tree = None;
    for frame in frames.into_iter().rev() {
        tree = Some(node(frame.name, frame.occurrences, tree.map(Box::new)));
    }
    tree.ok_or_else(|| Outcome::Usage(declaration("no command was parsed".to_owned())))
}

impl<'w, 'a, 'v, O> Walk<'w, 'a, 'v, O> {
    fn new(
        meta: &Meta,
        root: &'a Spec,
        index: Option<&'a Index>,
        frames: &'w mut Vec<Frame<'a, O>>,
        capture: Capture<'v, O>,
    ) -> Self {
        let mut walk = Self {
            version: meta.version,
            frames,
            depth: 0,
            capture,
            since_entry: 0,
            at: None,
        };
        walk.enter(meta.name, meta.about, root, index);
        walk
    }

    fn enter(
        &mut self,
        name: &'static str,
        text: &'static str,
        spec: &'a Spec,
        index: Option<&'a Index>,
    ) {
        if let Some(frame) = self.frames.get_mut(self.depth) {
            frame.name = name;
            frame.text = text;
            frame.spec = spec;
            frame.index = index;
            frame.cursor = 0;
            frame.first.clear();
            frame.first.resize(spec.args.len(), None);
            frame.occurrences.clear();
        } else {
            self.frames.push(Frame {
                name,
                text,
                spec,
                index,
                cursor: 0,
                first: vec![None; spec.args.len()],
                occurrences: Vec::new(),
            });
        }
        self.depth += 1;
        self.since_entry = 0;
    }

    fn leaf(&self) -> &Frame<'a, O> {
        &self.frames[self.depth - 1]
    }

    fn joined_path(&self, separator: char) -> String {
        let mut path = String::with_capacity(
            self.frames[..self.depth]
                .iter()
                .map(|f| f.name.len() + 1)
                .sum(),
        );
        for (i, frame) in self.frames[..self.depth].iter().enumerate() {
            if i != 0 {
                path.push(separator);
            }
            path.push_str(frame.name);
        }
        path
    }

    fn path(&self) -> String {
        self.joined_path(' ')
    }

    fn usage(&self, kind: UsageKind) -> Outcome {
        let command = self.path();
        let usage = help::usage_line(&command, self.leaf().spec);
        Outcome::Usage(Box::new(UsageError {
            kind,
            usage,
            index: self.at,
            command,
        }))
    }

    fn help_text(&self, long: bool) -> String {
        help::help_text(
            &self.path(),
            self.leaf().text,
            self.leaf().spec,
            self.globals(false),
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
        let globals = self.globals(!names.is_empty());
        Ok(help::help_text(&path, text, spec, globals, true))
    }

    fn version_text(&self) -> String {
        let mut name = self.joined_path('-');
        name.extend([" ", self.version, "\n"]);
        name
    }

    /// The global arguments visible to the current command, which are those of the root.
    fn globals(&self, descending: bool) -> &'a [Arg] {
        if descending || self.depth > 1 {
            &self.frames[0].spec.args
        } else {
            &[]
        }
    }

    fn run(&mut self, tokens: &'v [OsString]) -> Result<(), Outcome> {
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
    fn long(
        &mut self,
        text: &'v str,
        tokens: &'v [OsString],
        index: &mut usize,
    ) -> Result<(), Outcome> {
        let (name, inline) = match text.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (text, None),
        };
        let bare = name.strip_prefix("--").unwrap_or(name);
        let Some((owner, slot)) = self.find(Key::Long(bare)) else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: name.to_owned(),
            }));
        };
        self.take(
            owner,
            slot,
            inline.map(|v| Cow::Borrowed(OsStr::new(v))),
            tokens,
            index,
        )
    }

    /// Reads an option token that is not UTF-8. Only `--name=VALUE` with such a value
    /// can name a declared option, since every declared name is UTF-8.
    fn opaque(
        &mut self,
        token: &'v OsStr,
        tokens: &'v [OsString],
        index: &mut usize,
    ) -> Result<(), Outcome> {
        let bytes = token.as_encoded_bytes();
        let name = bytes
            .split_once(|byte| *byte == b'=')
            .and_then(|(name, _)| core::str::from_utf8(name).ok());
        let found = name
            .and_then(|name| name.strip_prefix("--"))
            .and_then(|bare| self.find(Key::Long(bare)));
        // The token as written, without any `=VALUE`.
        let written = || {
            let mut shown = lossy(token);
            if let Some(end) = shown.find('=') {
                shown.truncate(end);
            }
            shown
        };
        let Some((owner, slot)) = found else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: written(),
            }));
        };
        let Some(value) = after_equals(token) else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: written(),
            }));
        };
        self.take(owner, slot, Some(value), tokens, index)
    }

    /// Reads one short option, `-x`. A value comes from the next token.
    fn short(
        &mut self,
        text: &str,
        tokens: &'v [OsString],
        index: &mut usize,
    ) -> Result<(), Outcome> {
        let mut letters = text.chars().skip(1);
        let found = match (letters.next(), letters.next()) {
            (Some(letter), None) => self.find(Key::Short(letter)),
            _ => None,
        };
        let Some((owner, slot)) = found else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: text.to_owned(),
            }));
        };
        self.take(owner, slot, None, tokens, index)
    }

    /// Stores one named option with its inline value or the value in the next token.
    fn take(
        &mut self,
        owner: usize,
        slot: usize,
        inline: Option<Cow<'v, OsStr>>,
        tokens: &'v [OsString],
        index: &mut usize,
    ) -> Result<(), Outcome> {
        let arg = &self.frames[owner].spec.args[slot];
        match arg.kind {
            Kind::Switch => {
                if let Some(value) = inline {
                    return Err(self.usage(UsageKind::UnexpectedValue {
                        option: arg.display(),
                        value: lossy(&value),
                    }));
                }
                self.store(owner, slot, Input::Bare)
            }
            Kind::Optional => {
                let value = inline.map_or_else(
                    || arg.missing.map_or(Input::Bare, Input::Static),
                    Input::Attached,
                );
                self.store(owner, slot, value)
            }
            Kind::Value | Kind::Multiple | Kind::Positional => {
                let value = if let Some(value) = inline {
                    Input::Attached(value)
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
                    let position = *index;
                    *index += 1;
                    self.since_entry += 1;
                    Input::Token(position, next)
                };
                self.store(owner, slot, value)
            }
        }
    }

    fn find(&self, key: Key<'_>) -> Option<(usize, usize)> {
        let depth = self.depth - 1;
        if let Some(slot) = self.leaf().locate(key) {
            return Some((depth, slot));
        }
        if depth == 0 {
            return None;
        }
        let root = &self.frames[0];
        let slot = root.locate(key)?;
        root.spec.args[slot].global.then_some((0, slot))
    }

    /// Reads a token that is not an option: a subcommand name or the next positional value.
    /// A `literal` token follows `--` and never names a subcommand.
    fn positional(&mut self, token: &'v OsStr, literal: bool) -> Result<(), Outcome> {
        let depth = self.depth - 1;
        let spec: &'a Spec = self.frames[depth].spec;
        if let Some(variants) = &spec.subcommands {
            if literal {
                return Err(self.usage(UsageKind::UnknownArgument {
                    argument: lossy(token),
                }));
            }
            let name = token.to_str().unwrap_or("");
            let Some((position, variant)) = variants
                .iter()
                .enumerate()
                .find(|(_, variant)| variant.name == name)
            else {
                return Err(self.usage(UsageKind::UnknownSubcommand { name: lossy(token) }));
            };
            let text = if variant.details.is_empty() {
                variant.summary
            } else {
                variant.details
            };
            let index = self.frames[depth].index.map(|idx| &idx.children[position]);
            self.enter(variant.name, text, &variant.spec, index);
            return Ok(());
        }
        let cursor = self.frames[depth].cursor;
        let Some(offset) = spec.args[cursor..]
            .iter()
            .position(|arg| arg.kind == Kind::Positional)
        else {
            return Err(self.usage(UsageKind::UnknownArgument {
                argument: lossy(token),
            }));
        };
        let slot = cursor + offset;
        self.frames[depth].cursor = slot + usize::from(!spec.args[slot].many);
        let Some(position) = self.at else {
            unreachable!("a positional value has a token")
        };
        self.store(depth, slot, Input::Token(position, token))
    }

    /// Records one occurrence after checking its value and the repetition rule.
    fn store(&mut self, owner: usize, slot: usize, input: Input<'v>) -> Result<(), Outcome> {
        let named = self.at;
        let arg = &self.frames[owner].spec.args[slot];
        if let Input::Token(position, _) = input {
            self.at = Some(position);
        }
        if let Some(value) = input.value() {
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
        if !repeatable && let Some(first) = self.frames[owner].first[slot] {
            return Err(self.usage(UsageKind::Repeated {
                option: arg.display(),
                first: first.get() - 1,
            }));
        }
        let frame = &mut self.frames[owner];
        if frame.first[slot].is_none() {
            frame.first[slot] = named.and_then(|index| NonZeroUsize::new(index + 1));
        }
        frame.occurrences.push((self.capture)(arg.id, named, input));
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
                    self.globals(false),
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
        if let Err(kind) = validate(&self.frames[..self.depth]) {
            return Err(self.usage(kind));
        }
        for frame in &mut self.frames[..self.depth] {
            for (slot, arg) in frame.spec.args.iter().enumerate() {
                if let Some(default) = arg.default
                    && frame.first[slot].is_none()
                {
                    frame
                        .occurrences
                        .push((self.capture)(arg.id, None, Input::Static(default)));
                }
            }
        }
        Ok(())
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
fn after_equals(token: &OsStr) -> Option<Cow<'_, OsStr>> {
    use std::os::unix::ffi::OsStrExt;

    let bytes = token.as_bytes();
    let (_, value) = bytes.split_once(|byte| *byte == b'=')?;
    Some(Cow::Borrowed(OsStr::from_bytes(value)))
}

#[cfg(windows)]
fn after_equals(token: &OsStr) -> Option<Cow<'_, OsStr>> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let units: Vec<u16> = token.encode_wide().collect();
    let (_, value) = units.split_once(|unit| *unit == u16::from(b'='))?;
    Some(Cow::Owned(OsString::from_wide(value)))
}

#[cfg(not(any(unix, windows)))]
fn after_equals(_: &OsStr) -> Option<Cow<'_, OsStr>> {
    None
}

/// Whether `token` is written as an option: a hyphen and at least one more byte.
fn is_flag_like(token: &OsStr) -> bool {
    let bytes = token.as_encoded_bytes();
    bytes.len() > 1 && bytes[0] == b'-'
}

/// Resolve relations locally, then in path order starting at the root.
fn resolve<O>(frames: &[Frame<'_, O>], depth: usize, id: &str) -> Option<(usize, usize)> {
    let key = Key::Id(id);
    if let Some(slot) = frames[depth].locate(key) {
        return Some((depth, slot));
    }
    frames
        .iter()
        .enumerate()
        .find_map(|(i, f)| f.locate(key).map(|slot| (i, slot)))
}

fn validate<O>(frames: &[Frame<'_, O>]) -> Result<(), UsageKind> {
    let supplied = |depth: usize, id: &str| {
        resolve(frames, depth, id).is_some_and(|(owner, slot)| frames[owner].first[slot].is_some())
    };
    let display_of = |depth: usize, id: &str| {
        resolve(frames, depth, id).map_or_else(
            || id.to_owned(),
            |(owner, slot)| frames[owner].spec.args[slot].display(),
        )
    };
    for (depth, frame) in frames.iter().enumerate() {
        for (slot, arg) in frame.spec.args.iter().enumerate() {
            if frame.first[slot].is_none() {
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
        for (slot, arg) in frame.spec.args.iter().enumerate() {
            if frame.first[slot].is_none() {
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
        for (slot, arg) in frame.spec.args.iter().enumerate() {
            let needed = arg.required
                || arg
                    .required_unless
                    .is_some_and(|other| !supplied(depth, other));
            if needed && frame.first[slot].is_none() {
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
