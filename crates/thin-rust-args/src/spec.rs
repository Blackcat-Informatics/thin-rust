// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The declarations a command line is described by.
//!
//! A command is a [`Node`] (a struct of arguments, optionally with one subcommand field)
//! or a [`Subcommands`] enumeration (one variant per subcommand). Each supplies a [`Spec`]
//! describing what it accepts, and a `build` that turns the parsed [`Parsed`] tree into
//! the typed value the rest of the pipeline consumes. The engine in [`super::parse`]
//! reads only the specs, so parsing, help, versions and usage errors all come from the
//! same declaration.

use crate::matches::{ArgError, Matches, ValueChoice, check_choice};

/// How an argument consumes the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A bare switch, `--name`, that takes no value.
    Switch,
    /// One value, spelled `--name VALUE` or `--name=VALUE`. Repeating it is a usage error.
    Value,
    /// An optional value that must be spelled `--name=VALUE`. A bare `--name` is present
    /// without a value, or with the argument's missing value when one is declared.
    Optional,
    /// A repeatable value, spelled `--name VALUE`, collected in the order written.
    Multiple,
    /// A value filled into the next unfilled positional slot, in declaration order.
    Positional,
}

/// A parse-time check of one raw value. `Ok` admits the value; `Err` carries the reason
/// the usage error will quote.
pub type Check = fn(&str) -> Result<(), String>;

/// One declared argument.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent declared property of one argument"
)]
pub struct Arg {
    /// The identifier the value is stored and looked up under; it is also the name
    /// `requires`, `conflicts` and groups refer to.
    pub id: &'static str,
    /// The long option name without its leading `--`, or `None` for a positional.
    pub long: Option<&'static str>,
    /// A one-letter alias written `-x`, or `None`. `h` and `V` belong to help and version.
    pub short: Option<char>,
    /// How the argument takes its value.
    pub kind: Kind,
    /// The placeholder shown in usage and help text.
    pub value_name: &'static str,
    /// The help text shown for this argument.
    pub help: &'static str,
    /// A global argument is accepted on the root command and on every subcommand.
    pub global: bool,
    /// The argument must be present.
    pub required: bool,
    /// The argument must be present unless the named argument is.
    pub required_unless: Option<&'static str>,
    /// The value supplied when the argument is absent.
    pub default: Option<&'static str>,
    /// The value supplied when an [`Kind::Optional`] argument is given without `=VALUE`.
    pub missing: Option<&'static str>,
    /// Whether a value may begin with a hyphen.
    pub hyphen: bool,
    /// Whether the value must be UTF-8 text. A path argument is not.
    pub text: bool,
    /// Whether a positional takes every remaining value. Only the last positional may.
    pub many: bool,
    /// Arguments that must also be present when this one is.
    pub requires: &'static [&'static str],
    /// Arguments that may not be present together with this one.
    pub conflicts: &'static [&'static str],
    /// The legal values `--help` lists, each with its description (empty when it has
    /// none). Empty when the value is unconstrained.
    pub possible: fn() -> Vec<(&'static str, &'static str)>,
    /// The value check run for every occurrence, or `None` for an unchecked value.
    pub check: Option<Check>,
}

impl Arg {
    /// A declaration with no relations, defaults or checks.
    #[must_use]
    pub fn new(id: &'static str, kind: Kind, value_name: &'static str, help: &'static str) -> Self {
        Self {
            id,
            long: None,
            short: None,
            kind,
            value_name,
            help,
            global: false,
            required: false,
            required_unless: None,
            default: None,
            missing: None,
            hyphen: false,
            text: true,
            many: false,
            requires: &[],
            conflicts: &[],
            possible: || Vec::new(),
            check: None,
        }
    }

    /// Sets the long option name, without its leading `--`.
    #[must_use]
    pub fn long(mut self, name: &'static str) -> Self {
        self.long = Some(name);
        self
    }

    /// Sets a one-letter alias, written `-x`. It takes its value from the next token.
    #[must_use]
    pub fn short(mut self, letter: char) -> Self {
        self.short = Some(letter);
        self
    }

    /// Lets the last positional take every remaining value, in the order written.
    #[must_use]
    pub fn many(mut self) -> Self {
        self.many = true;
        self
    }

    /// Makes the argument accepted on every subcommand as well as the root command.
    #[must_use]
    pub fn global(mut self) -> Self {
        self.global = true;
        self
    }

    /// Makes the argument unconditionally required.
    #[must_use]
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// Makes the argument required unless `other` is present.
    #[must_use]
    pub fn required_unless(mut self, other: &'static str) -> Self {
        self.required_unless = Some(other);
        self
    }

    /// Supplies `value` when the argument is absent.
    #[must_use]
    pub fn default_value(mut self, value: &'static str) -> Self {
        self.default = Some(value);
        self
    }

    /// Supplies `value` when an optional-value argument is given without `=VALUE`.
    #[must_use]
    pub fn missing_value(mut self, value: &'static str) -> Self {
        self.missing = Some(value);
        self
    }

    /// Lets a value begin with a hyphen.
    #[must_use]
    pub fn allow_hyphen(mut self) -> Self {
        self.hyphen = true;
        self
    }

    /// Marks the value as a filesystem path that need not be UTF-8.
    #[must_use]
    pub fn binary(mut self) -> Self {
        self.text = false;
        self
    }

    /// Requires each named argument to be present whenever this one is.
    #[must_use]
    pub fn requires(mut self, ids: &'static [&'static str]) -> Self {
        self.requires = ids;
        self
    }

    /// Refuses each named argument whenever this one is present.
    #[must_use]
    pub fn conflicts(mut self, ids: &'static [&'static str]) -> Self {
        self.conflicts = ids;
        self
    }

    /// Constrains the value to the names of `T`, aliases included.
    #[must_use]
    pub fn choice<T: ValueChoice>(mut self) -> Self {
        self.possible = names_of::<T>;
        self.check = Some(check_choice::<T>);
        self
    }

    /// Lists `names` as the legal values of a value parsed by a hand-written parser.
    #[must_use]
    pub fn possible(mut self, names: fn() -> Vec<(&'static str, &'static str)>) -> Self {
        self.possible = names;
        self
    }

    /// Runs `check` on every occurrence of the value.
    #[must_use]
    pub fn checked(mut self, check: Check) -> Self {
        self.check = Some(check);
        self
    }

    /// The name a usage error quotes for this argument: `--name <VALUE>` or `<VALUE>`.
    #[must_use]
    pub fn display(&self) -> String {
        let mut out = String::new();
        self.push_display(&mut out);
        out
    }

    pub(crate) fn push_display(&self, out: &mut String) {
        if let Some(long) = self.long {
            out.extend(["--", long]);
            match self.kind {
                Kind::Switch => {}
                Kind::Optional => out.extend(["[=<", self.value_name, ">]"]),
                _ => out.extend([" <", self.value_name, ">"]),
            }
        } else {
            out.extend(["<", self.value_name, ">"]);
        }
    }

    /// The first rule this one declaration breaks, if any.
    fn fault(&self) -> Option<String> {
        let id = self.id;
        if self.kind == Kind::Positional {
            if self.long.is_some() || self.short.is_some() {
                return Some(format!("positional '{id}' has an option name"));
            }
        } else if self.long.is_none() {
            return Some(format!("option '{id}' has no long name"));
        } else if self.many {
            return Some(format!("option '{id}' is marked as a repeating positional"));
        }
        if let Some(long) = self.long
            && (long == "help"
                || long == "version"
                || long.is_empty()
                || long.starts_with('-')
                || long.contains(|letter: char| letter == '=' || letter.is_whitespace()))
        {
            return Some(format!("option '{id}' has the unusable name '--{long}'"));
        }
        if let Some(short) = self.short
            && (short == 'h' || short == 'V' || !short.is_ascii_alphabetic())
        {
            return Some(format!("option '{id}' has the unusable name '-{short}'"));
        }
        None
    }
}

/// A set of arguments of which exactly one may be present, and at least one when
/// `required` is set.
#[derive(Clone, Copy, Debug)]
pub struct Group {
    /// The identifiers of the member arguments.
    pub ids: &'static [&'static str],
    /// Whether one member must be present.
    pub required: bool,
}

/// The arguments and subcommands one command accepts.
#[derive(Debug, Default)]
pub struct Spec {
    /// The arguments this command declares.
    pub args: Vec<Arg>,
    /// The exclusive groups among those arguments.
    pub groups: Vec<Group>,
    /// The subcommands this command requires, or `None` when it takes none.
    pub subcommands: Option<Vec<Variant>>,
}

impl Spec {
    /// Checks the declaration before any argument is read.
    ///
    /// # Errors
    ///
    /// Returns the first fault: an identifier declared twice in one command, a long or
    /// short name declared twice in one command or against a global argument of the
    /// root, a name reserved for help and version or one that cannot be typed, a short
    /// name that is not one ASCII letter, a global argument below the root, a positional
    /// with an option name, an option without a long name, a repeating positional that
    /// is not last, a subcommand named twice or with a name that cannot select it, or a
    /// relation that names no declared argument.
    pub fn validate(&self) -> Result<(), ArgError> {
        let mut known = Vec::new();
        self.collect_ids(&mut known);
        self.validate_under(None, &known).map_err(ArgError)
    }

    fn collect_ids(&self, known: &mut Vec<&'static str>) {
        known.extend(self.args.iter().map(|arg| arg.id));
        for variant in self.subcommands.iter().flatten() {
            variant.spec.collect_ids(known);
        }
    }

    /// `inherited` holds the root's global arguments, or `None` at the root itself.
    fn validate_under(
        &self,
        inherited: Option<&[&Arg]>,
        known: &[&'static str],
    ) -> Result<(), String> {
        let globals = inherited.unwrap_or_default();
        for (position, arg) in self.args.iter().enumerate() {
            if let Some(fault) = arg.fault() {
                return Err(fault);
            }
            if arg.global && inherited.is_some() {
                return Err(format!(
                    "argument '{}' is global below the root command",
                    arg.id
                ));
            }
            let earlier = &self.args[..position];
            if earlier.iter().any(|other| other.id == arg.id) {
                return Err(format!("argument '{}' is declared twice", arg.id));
            }
            let others = || earlier.iter().chain(globals.iter().copied());
            if let Some(long) = arg.long
                && others().any(|other| other.long == Some(long))
            {
                return Err(format!("option '--{long}' is declared twice"));
            }
            if let Some(short) = arg.short
                && others().any(|other| other.short == Some(short))
            {
                return Err(format!("option '-{short}' is declared twice"));
            }
            let later_positional = self.args[position + 1..]
                .iter()
                .any(|other| other.kind == Kind::Positional);
            if arg.many && later_positional {
                return Err(format!("repeating positional '{}' is not the last", arg.id));
            }
            let named = arg
                .requires
                .iter()
                .chain(arg.conflicts)
                .chain(&arg.required_unless);
            if let Some(unknown) = named.into_iter().find(|id| !known.contains(id)) {
                return Err(format!(
                    "argument '{}' names the undeclared '{unknown}'",
                    arg.id
                ));
            }
        }
        for group in &self.groups {
            if let Some(unknown) = group.ids.iter().find(|id| !known.contains(id)) {
                return Err(format!("a group names the undeclared '{unknown}'"));
            }
        }
        self.validate_children(inherited, known)
    }

    fn validate_children(
        &self,
        inherited: Option<&[&Arg]>,
        known: &[&'static str],
    ) -> Result<(), String> {
        let Some(variants) = &self.subcommands else {
            return Ok(());
        };
        let root_globals;
        let inherited = if let Some(globals) = inherited {
            globals
        } else {
            root_globals = self
                .args
                .iter()
                .filter(|arg| arg.global)
                .collect::<Vec<_>>();
            &root_globals
        };
        for (position, variant) in variants.iter().enumerate() {
            if variant.name.is_empty()
                || variant.name.starts_with('-')
                || variant.name.contains(char::is_whitespace)
            {
                return Err(format!(
                    "subcommand '{}' has an unusable name",
                    variant.name
                ));
            }
            if variants[..position]
                .iter()
                .any(|other| other.name == variant.name)
            {
                return Err(format!("subcommand '{}' is declared twice", variant.name));
            }
            variant.spec.validate_under(Some(inherited), known)?;
        }
        Ok(())
    }
}

/// One subcommand: its name, its one-line summary, its full description and its spec.
#[derive(Debug)]
pub struct Variant {
    /// The subcommand name as typed.
    pub name: &'static str,
    /// The one-line summary listed in the parent's help.
    pub summary: &'static str,
    /// The full description shown by the subcommand's help.
    pub details: &'static str,
    /// The declaration of the subcommand.
    pub spec: Spec,
}

/// The canonical names of `T`, in declaration order.
fn names_of<T: ValueChoice>() -> Vec<(&'static str, &'static str)> {
    T::NAMES
        .iter()
        .enumerate()
        .map(|(index, name)| (*name, T::DOCS.get(index).copied().unwrap_or("")))
        .collect()
}

/// A command node: a set of arguments, optionally followed by one subcommand.
pub trait Node: Sized {
    /// The arguments this node declares.
    fn args() -> Vec<Arg>;

    /// The argument groups this node declares. A node declares none unless it overrides this.
    #[must_use]
    fn groups() -> Vec<Group> {
        Vec::new()
    }

    /// The subcommands this node requires, or `None` when it takes none.
    #[must_use]
    fn subcommands() -> Option<Vec<Variant>> {
        None
    }

    /// The arguments and subcommands this node accepts.
    #[must_use]
    fn spec() -> Spec {
        Spec {
            args: Self::args(),
            groups: Self::groups(),
            subcommands: Self::subcommands(),
        }
    }

    /// Builds the node from its parsed arguments and, when it has a subcommand, the
    /// parsed subcommand.
    ///
    /// # Errors
    ///
    /// Returns an error when a value cannot be read back from its parsed form. The engine
    /// has already checked every value against its declaration, so this reports only a
    /// declaration that disagrees with the struct it builds.
    fn build(parsed: &Parsed) -> Result<Self, ArgError>;
}

/// An enumeration with one variant per subcommand.
pub trait Subcommands: Sized {
    /// One entry per variant, in the order the help text lists them.
    fn variants() -> Vec<Variant>;

    /// Builds the variant named by `parsed`.
    ///
    /// # Errors
    ///
    /// Returns an error when `parsed` names no variant or a value cannot be read back, as
    /// [`Node::build`] does.
    fn build(parsed: &Parsed) -> Result<Self, ArgError>;
}

/// One parsed command: its name, the values supplied to it, and its selected subcommand.
#[derive(Debug)]
pub struct Parsed {
    /// The command name.
    pub name: &'static str,
    /// The values supplied to this command.
    pub matches: Matches,
    /// The selected subcommand, if any.
    pub sub: Option<Box<Self>>,
}

impl Parsed {
    /// The selected subcommand.
    ///
    /// # Errors
    ///
    /// Returns an error when no subcommand was selected. The engine requires one whenever
    /// the spec declares subcommands, so this reports a declaration that disagrees with
    /// the struct it builds.
    pub fn subcommand(&self) -> Result<&Self, ArgError> {
        self.sub.as_deref().ok_or_else(|| {
            ArgError(format!(
                "expected the name of a subcommand after {}",
                self.name
            ))
        })
    }
}
