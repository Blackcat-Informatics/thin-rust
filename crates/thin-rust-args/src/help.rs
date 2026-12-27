// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The rendering of usage lines and `--help` text, from the same declarations the parser
//! reads.
//!
//! Documentation text is declared as source doc comments. A paragraph is its lines joined
//! by one space; paragraphs are separated by a blank line. The *summary* of a text is its
//! first paragraph without a trailing period, and it is all `-h` shows. The *full* text
//! is every paragraph, and `--help` shows it. A command whose arguments have a full text
//! longer than their summary, or choices with descriptions, renders `--help` with one
//! block per argument; every other command renders both forms alike.

use crate::spec::{Arg, Kind, Spec};

const INDENT: &str = "          ";

fn has_paragraphs(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).skip_while(|s| s.is_empty());
    lines.any(str::is_empty) && lines.any(|s| !s.is_empty())
}

// Append trimmed lines directly. Only a summary drops its last single period.
fn push_text(out: &mut String, text: &str, verbose: bool, indent: &str) -> bool {
    let full = verbose && has_paragraphs(text);
    let start = out.len();
    let mut gap = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            gap = out.len() != start;
        } else {
            if gap {
                if !full {
                    break;
                }
                out.extend(["\n", indent, "\n", indent]);
                gap = false;
            } else if out.len() > start {
                out.push(' ');
            } else {
                out.push_str(indent);
            }
            out.push_str(line);
        }
    }
    let appended = &out.as_bytes()[start..];
    if !full && appended.ends_with(b".") && !appended.ends_with(b"..") {
        out.pop();
        if out.len() == start + indent.len() {
            out.truncate(start);
        }
    }
    out.len() > start
}

fn is_verbose(arg: &Arg) -> bool {
    has_paragraphs(arg.help) || (arg.possible)().iter().any(|(_, doc)| !doc.is_empty())
}

pub(crate) fn usage_line(path: &str, spec: &Spec) -> String {
    let mut out = String::new();
    push_usage(&mut out, path, spec);
    out
}

fn push_usage(out: &mut String, path: &str, spec: &Spec) {
    out.extend(["Usage: ", path, " [OPTIONS]"]);
    for arg in spec
        .args
        .iter()
        .filter(|a| a.kind != Kind::Positional && a.required)
    {
        out.push(' ');
        arg.push_display(out);
    }
    for group in spec.groups.iter().filter(|group| group.required) {
        out.push_str(" <");
        for (i, arg) in group
            .ids
            .iter()
            .filter_map(|id| spec.args.iter().find(|arg| arg.id == *id))
            .enumerate()
        {
            if i > 0 {
                out.push('|');
            }
            arg.push_display(out);
        }
        out.push('>');
    }
    for arg in spec.args.iter().filter(|arg| arg.kind == Kind::Positional) {
        out.push(' ');
        positional(out, arg);
    }
    if spec.subcommands.is_some() {
        out.push_str(" <COMMAND>");
    }
}

pub(crate) fn help_text(path: &str, text: &str, spec: &Spec, root: &[Arg], long: bool) -> String {
    let mut out = String::new();
    help_into(&mut out, path, text, spec, root, long);
    out
}

pub(crate) fn help_into(
    out: &mut String,
    path: &str,
    text: &str,
    spec: &Spec,
    root: &[Arg],
    long: bool,
) {
    let args = spec.args.iter().chain(root.iter().filter(|arg| arg.global));
    let has_full = has_paragraphs(text) || args.clone().any(is_verbose);
    let verbose = long && has_full;
    if push_text(out, text, verbose, "") {
        out.push_str("\n\n");
    }
    push_usage(out, path, spec);
    out.push('\n');
    if let Some(variants) = &spec.subcommands {
        let width = variants
            .iter()
            .map(|v| v.name.len())
            .chain(["help".len()])
            .max()
            .unwrap_or(0);
        out.push_str("\nCommands:\n");
        for variant in variants {
            push_command(out, variant.name, variant.summary, width);
        }
        push_command(
            out,
            "help",
            "Show help for this command or a named subcommand",
            width,
        );
    }
    let positionals = spec.args.iter().filter(|arg| arg.kind == Kind::Positional);
    if let Some(width) = positionals
        .clone()
        .map(|arg| arg.value_name.len() + 2 + 3 * usize::from(arg.many))
        .max()
    {
        out.push_str("\nArguments:\n");
        push_entries(out, positionals, verbose, Some(width));
    }
    out.push_str("\nOptions:\n");
    let options = args.filter(|arg| arg.kind != Kind::Positional);
    let any_options = push_entries(out, options, verbose, None);
    let print_help = if has_full && !verbose {
        "Show the short help text. Use --help for the full text"
    } else if verbose {
        "Show the full help text. Use -h for the short text"
    } else {
        "Show this help text"
    };
    if verbose && any_options {
        out.push('\n');
    }
    out.extend(["  -h, --help\n", INDENT, print_help, "\n"]);
    if verbose {
        out.push('\n');
    }
    out.extend(["  -V, --version\n", INDENT, "Print the program version\n"]);
}

fn push_command(out: &mut String, name: &str, summary: &str, width: usize) {
    out.extend(["  ", name]);
    out.extend(std::iter::repeat_n(' ', width - name.len() + 2));
    push_text(out, summary, false, "");
    out.push('\n');
}

fn positional(out: &mut String, arg: &Arg) {
    let (open, close) = if arg.required { ("<", ">") } else { ("[", "]") };
    out.extend([open, arg.value_name, close]);
    if arg.many {
        out.push_str("...");
    }
}

fn push_entries<'a>(
    out: &mut String,
    args: impl Iterator<Item = &'a Arg>,
    verbose: bool,
    width: Option<usize>,
) -> bool {
    let mut any = false;
    for arg in args {
        if verbose && any {
            out.push('\n');
        }
        any = true;
        out.push_str("  ");
        let start = out.len();
        if arg.kind == Kind::Positional {
            positional(out, arg);
        } else {
            if let Some(letter) = arg.short {
                out.push('-');
                out.push(letter);
                out.push_str(", ");
            } else {
                out.push_str("    ");
            }
            arg.push_display(out);
        }
        if verbose {
            out.push('\n');
            push_verbose(out, arg);
        } else {
            if let Some(width) = width {
                out.extend(std::iter::repeat_n(' ', width - (out.len() - start) + 2));
            } else {
                out.extend(["\n", INDENT]);
            }
            let has_text = push_text(out, arg.help, false, "");
            let choices = (arg.possible)();
            push_notes(out, arg, &choices, has_text, false);
            out.push('\n');
        }
    }
    any
}

fn push_notes(out: &mut String, arg: &Arg, choices: &[(&str, &str)], body: bool, verbose: bool) {
    if arg.default.is_none() && choices.is_empty() {
        if verbose && !body {
            out.extend([INDENT, "\n"]);
        }
        return;
    }
    if body {
        if verbose {
            out.extend([INDENT, "\n"]);
        } else {
            out.push(' ');
        }
    }
    if verbose {
        out.push_str(INDENT);
    }
    if let Some(default) = arg.default {
        out.extend(["[used when not given: ", default, "]"]);
        if !choices.is_empty() {
            if verbose {
                out.extend(["\n", INDENT]);
            } else {
                out.push(' ');
            }
        }
    }
    if !choices.is_empty() {
        out.push_str("allowed: ");
        for (i, (name, _)) in choices.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(name);
        }
    }
    if verbose {
        out.push('\n');
    }
}

fn push_verbose(out: &mut String, arg: &Arg) {
    let body = push_text(out, arg.help, true, INDENT);
    if body {
        out.push('\n');
    }
    let possible = (arg.possible)();
    let listed = possible.iter().any(|(_, doc)| !doc.is_empty());
    if listed {
        if body {
            out.push('\n');
        }
        out.extend([INDENT, "Accepted values:\n"]);
        let width = possible
            .iter()
            .map(|(name, _)| name.len())
            .max()
            .unwrap_or(0);
        for (value, doc) in &possible {
            out.extend([INDENT, "- ", value]);
            if !doc.is_empty() {
                out.push(':');
                out.extend(std::iter::repeat_n(' ', width - value.len() + 1));
                out.push_str(doc);
            }
            out.push('\n');
        }
    }
    push_notes(
        out,
        arg,
        if listed { &[] } else { &possible },
        body || listed,
        true,
    );
}
