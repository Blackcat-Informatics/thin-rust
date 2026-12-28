// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A declarative command-line parser that reads no environment or filesystem.
//!
//! Each command is declared once as data: a [`Spec`] of [`Arg`] declarations and, for a
//! subcommand group, a list of [`Variant`]s. The same declaration drives the walk over
//! the command line, the `--help` and `--version` text, the list of legal values in a
//! usage error, and the typed command a [`Node`] or [`Subcommands`] builds from the
//! parsed values.
//!
//! Use [`Spec::prepare`] to validate once and reuse a declaration for owned
//! or borrowed parses. [`PreparedSpec::help_into`] appends to an existing string.
//!
//! Parsing reads only its arguments. It never reads the environment, the filesystem or
//! the terminal, so the same arguments produce the same outcome on every host. A refusal
//! is an [`Outcome::Usage`] carrying the complete diagnostic; the binary writes it to
//! standard error and exits 2. A declaration is checked before any argument is read.

#![forbid(unsafe_code)]

mod error;
mod help;
mod matches;
mod parse;
mod spec;

pub use error::{UsageError, UsageKind};
pub use matches::{ArgError, Matches, Occurrence, ValueChoice, parse_number};
pub use parse::{
    BorrowedOccurrence, BorrowedParsed, Meta, Outcome, ParseWorkspace, ParsedView, PreparedSpec,
    parse, parse_spec,
};
pub use spec::{Arg, Check, Group, Kind, Node, Parsed, Spec, Subcommands, Variant};
