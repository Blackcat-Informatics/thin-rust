// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The typed refusal of a command line.
//!
//! A refusal carries the option, the offending value and the legal values as data. It is
//! rendered to text, and mapped to status 2, only where the binary writes it.

use std::fmt;

/// Why a command line was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UsageKind {
    /// An option or stray argument the command does not declare.
    UnknownArgument {
        /// The token as written. A long option is given without its `=VALUE`.
        argument: String,
    },
    /// A word in subcommand position that names no subcommand.
    UnknownSubcommand {
        /// The word as written.
        name: String,
    },
    /// An option that takes a value was last, or was followed by another option.
    MissingValue {
        /// The option as declared, with its value placeholder.
        option: String,
        /// The legal values of the option, empty when it is not a closed set.
        legal: Vec<String>,
    },
    /// A value attached with `=` to an option that takes none.
    UnexpectedValue {
        /// The option as declared.
        option: String,
        /// The attached value.
        value: String,
    },
    /// A value that is not valid UTF-8 where the option reads text.
    InvalidUtf8 {
        /// The option as declared, with its value placeholder.
        option: String,
    },
    /// A value the option's declaration refuses.
    InvalidValue {
        /// The option as declared, with its value placeholder.
        option: String,
        /// The offending value.
        value: String,
        /// The refusal reason, which names the legal values when the option has a closed set.
        reason: String,
        /// The legal values of the option, empty when it is not a closed set.
        legal: Vec<String>,
    },
    /// A single-valued option given more than once.
    Repeated {
        /// The option as declared.
        option: String,
        /// The position of the first occurrence in the supplied arguments.
        first: usize,
    },
    /// An option given without one it requires.
    Requires {
        /// The option present.
        option: String,
        /// The option it needs.
        needs: String,
    },
    /// Two options that exclude each other, both present.
    Conflicts {
        /// The first option.
        option: String,
        /// The option it excludes.
        other: String,
    },
    /// Required options that were not supplied.
    MissingRequired {
        /// Each missing option, as declared.
        options: Vec<String>,
    },
    /// A command that needs a subcommand and was given none.
    MissingSubcommand {
        /// The command's name.
        command: String,
        /// The legal subcommand names.
        subcommands: Vec<String>,
    },
    /// A declaration that [`Spec::validate`](crate::Spec::validate) refuses, or one that
    /// disagrees with the struct it builds. It names no usage line.
    Declaration {
        /// What disagreed.
        message: String,
    },
}

/// A refused command line: the reason and the usage line of the command that refused it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UsageError {
    /// The reason.
    pub kind: UsageKind,
    /// The usage line of the command that refused the line, empty when none applies.
    pub usage: String,
    /// The position, in the supplied arguments, of the token that was refused: the
    /// option for a missing value or a repetition, and the token holding the value for
    /// a refused value. `None` when the line as a whole was refused.
    pub index: Option<usize>,
    /// The names of the command that refused the line, from the root, joined by spaces.
    /// Empty when the declaration was refused.
    pub command: String,
}

/// Writes the legal values of a closed set on their own line.
fn write_legal(f: &mut fmt::Formatter<'_>, legal: &[String]) -> fmt::Result {
    if legal.is_empty() {
        Ok(())
    } else {
        write!(f, "\n  allowed: {}", legal.join(", "))
    }
}

impl UsageKind {
    /// Whether the refusal names the command's usage line: a refusal of one option's value
    /// does not, because the line says nothing about it.
    const fn shows_usage(&self) -> bool {
        !matches!(
            self,
            Self::MissingValue { .. }
                | Self::InvalidValue { .. }
                | Self::InvalidUtf8 { .. }
                | Self::Declaration { .. }
        )
    }
}

impl fmt::Display for UsageKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownArgument { argument } => {
                write!(f, "unknown argument '{argument}'")
            }
            Self::UnknownSubcommand { name } => write!(f, "no subcommand is named '{name}'"),
            Self::MissingValue { option, legal } => {
                write!(f, "no value was given for {option}")?;
                write_legal(f, legal)
            }
            Self::UnexpectedValue { option, value } => write!(
                f,
                "the option {option} takes no value, but '{value}' was given"
            ),
            Self::InvalidUtf8 { option } => {
                write!(f, "the value for {option} is not valid UTF-8 text")
            }
            Self::InvalidValue {
                option,
                value,
                reason,
                legal,
            } => {
                if legal.is_empty() {
                    write!(f, "the value '{value}' for {option} was refused: {reason}")
                } else {
                    write!(
                        f,
                        "the value '{value}' for {option} is not one of the accepted values"
                    )?;
                    write_legal(f, legal)
                }
            }
            Self::Repeated { option, .. } => {
                write!(f, "the option {option} may be given only once")
            }
            Self::Requires { option, needs } => {
                write!(f, "the option {option} needs {needs} to be given too")
            }
            Self::Conflicts { option, other } => {
                write!(
                    f,
                    "the options {option} and {other} cannot be used together"
                )
            }
            Self::MissingRequired { options } => {
                write!(f, "missing required arguments:\n  {}", options.join("\n  "))
            }
            Self::MissingSubcommand {
                command,
                subcommands,
            } => write!(
                f,
                "expected the name of a subcommand after {command}\n  valid subcommand names: {}",
                subcommands.join(", ")
            ),
            Self::Declaration { message } => f.write_str(message),
        }
    }
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "error: {}", self.kind)?;
        if self.usage.is_empty() {
            Ok(())
        } else if self.kind.shows_usage() {
            write!(
                f,
                "\n{}\n\nThe option --help shows the full description.\n",
                self.usage
            )
        } else {
            write!(f, "\nThe option --help shows the full description.\n")
        }
    }
}

impl std::error::Error for UsageError {}

impl thin_rust_error::StructuredError for UsageKind {
    thin_rust_error::error_visit! {
        UnknownArgument { argument } => "usage-unknown-argument" { "argument" => Text(argument) },
        UnknownSubcommand { name } => "usage-unknown-subcommand" { "name" => Text(name) },
        MissingValue { option, legal } => "usage-missing-value" {
            "option" => Text(option),
            "legal" => List(legal.iter().map(|value| thin_rust_error::ErrorValue::Text(value))),
        },
        UnexpectedValue { option, value } => "usage-unexpected-value" {
            "option" => Text(option),
            "value" => Text(value),
        },
        InvalidUtf8 { option } => "usage-invalid-utf8" { "option" => Text(option) },
        InvalidValue { option, value, reason, legal } => "usage-invalid-value" {
            "option" => Text(option),
            "value" => Text(value),
            "reason" => Message(reason),
            "legal" => List(legal.iter().map(|value| thin_rust_error::ErrorValue::Text(value))),
        },
        Repeated { option, first } => "usage-repeated" {
            "option" => Text(option),
            "first" => Unsigned(*first as u128),
        },
        Requires { option, needs } => "usage-requires" {
            "option" => Text(option),
            "needs" => Text(needs),
        },
        Conflicts { option, other } => "usage-conflicts" {
            "option" => Text(option),
            "other" => Text(other),
        },
        MissingRequired { options } => "usage-missing-required" {
            "options" => List(options.iter().map(|value| thin_rust_error::ErrorValue::Text(value))),
        },
        MissingSubcommand { command, subcommands } => "usage-missing-subcommand" {
            "command" => Text(command),
            "subcommands" => List(subcommands.iter().map(|value| thin_rust_error::ErrorValue::Text(value))),
        },
        Declaration { message } => "usage-declaration" { "message" => Message(message) },
    }
}

impl thin_rust_error::StructuredError for UsageError {
    thin_rust_error::error_visit! {
        @record self { kind, usage, index, command } => "usage" {
            "kind" => Record(&self.kind),
            "usage" => Message(&self.usage),
            "index" => Value(self.index.map_or(
                thin_rust_error::ErrorValue::Absent,
                |index| thin_rust_error::ErrorValue::Unsigned(index as u128),
            )),
            "command" => Text(&self.command),
        }
    }
}
