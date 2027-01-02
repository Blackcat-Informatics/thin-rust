// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A strict reader of the layout that the writer produces, for the round trip.
//!
//! It follows the productions of YAML 1.2.2 and shares no code with the crate. It
//! covers what the README names and panics on anything else: a comment, a directive,
//! space at the end of a line, or an unusual indentation.
#![expect(
    clippy::string_slice,
    clippy::unwrap_used,
    reason = "a panic here is a failed test"
)]

/// The anchor and the tag.
pub(crate) type Named = (Option<String>, Option<String>);

/// What a reader sees: layout and style are gone, except that a plain scalar is known.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    Document,
    Sequence(Named),
    Mapping(Named),
    End,
    Scalar(Named, String, bool),
    Alias(String),
}

pub(crate) fn read(text: &str) -> Vec<Seen> {
    let raw = text.chars().find(|&c| !is_written_raw(c));
    assert_eq!(raw, None, "a character that needs an escape");
    let mut reader = Reader {
        text,
        at: 0,
        seen: Vec::new(),
    };
    while !reader.rest().is_empty() {
        let marked = reader.take("---\n");
        assert!(
            marked || reader.seen.is_empty(),
            "a later document without a marker"
        );
        reader.seen.push(Seen::Document);
        if reader.at_boundary() {
            assert!(marked, "an empty document without a marker");
            reader.scalar((None, None), "", true);
        } else {
            reader.block_node(-1, true);
        }
        assert!(
            reader.at_boundary(),
            "text after the root: {:?}",
            reader.rest()
        );
        reader.take("...\n");
    }
    reader.seen
}

/// A character of a line [27], or the one line break that the writer uses.
fn is_written_raw(c: char) -> bool {
    matches!(c, '\t' | '\n' | ' '..='~' | '\u{85}' | '\u{A0}'..='\u{FFFD}' | '\u{10000}'..)
        && c != '\u{FEFF}'
}

const FLOW_INDICATORS: [char; 5] = [',', '[', ']', '{', '}'];

fn is_edge(next: Option<char>) -> bool {
    matches!(next, None | Some(' ' | '\t' | '\n'))
}

/// A document marker [206].
fn is_marker(line: &str) -> bool {
    let after = line.strip_prefix("---").or(line.strip_prefix("..."));
    after.is_some_and(|after| is_edge(after.chars().next()))
}

/// Line folding in a flow scalar [73], [74].
fn fold(raw: &str) -> String {
    let lines: Vec<&str> = raw.split('\n').collect();
    let mut value = String::new();
    let mut breaks = 0;
    for (index, line) in lines.iter().enumerate() {
        let mut line = *line;
        if index > 0 {
            line = line.trim_start_matches([' ', '\t']);
            breaks += 1;
        }
        if index + 1 < lines.len() {
            line = line.trim_end_matches([' ', '\t']);
        }
        if line.is_empty() && index > 0 && index + 1 < lines.len() {
            continue;
        }
        match breaks {
            0 => {}
            1 => value.push(' '),
            _ => value.extend(std::iter::repeat_n('\n', breaks - 1)),
        }
        breaks = 0;
        value.push_str(line);
    }
    value
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    seen: Vec<Seen>,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn take(&mut self, token: &str) -> bool {
        let found = self.rest().starts_with(token);
        if found {
            self.at += token.len();
        }
        found
    }

    fn expect(&mut self, token: &str) {
        assert!(self.take(token), "no {token:?} at {:?}", self.rest());
    }

    /// An indicator that white space or a line end follows.
    fn at_indicator(&self, token: char) -> bool {
        self.rest()
            .strip_prefix(token)
            .is_some_and(|rest| is_edge(rest.chars().next()))
    }

    /// The end of the document content: the end of the stream or a marker [206].
    fn at_boundary(&self) -> bool {
        let rest = self.rest();
        rest.is_empty() || is_marker(rest)
    }

    fn column(&self) -> isize {
        let start = self.text[..self.at].rfind('\n').map_or(0, |at| at + 1);
        isize::try_from(self.at - start).unwrap()
    }

    /// At the start of a line, move to its text if that is at `column`.
    fn at_column(&mut self, column: isize) -> bool {
        if self.at_boundary() {
            return false;
        }
        let spaces = self.rest().len() - self.rest().trim_start_matches(' ').len();
        let found = isize::try_from(spaces) == Ok(column);
        if found {
            self.at += spaces;
        }
        found
    }

    fn scalar(&mut self, named: Named, value: &str, plain: bool) {
        self.seen.push(Seen::Scalar(named, value.to_owned(), plain));
    }

    fn until(&mut self, stop: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.find(stop).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    /// Node properties [96] and the white space after each.
    fn named(&mut self, flow: bool) -> Named {
        let ends = move |c: char| is_edge(Some(c)) || (flow && FLOW_INDICATORS.contains(&c));
        let mut named = (None, None);
        loop {
            if named == (None, None) && self.take("&") {
                named.0 = Some(self.until(ends).to_owned());
            } else if named.1.is_none() && self.take("!<") {
                named.1 = Some(self.until(|c| c == '>').to_owned());
                self.expect(">");
            } else if named.1.is_none() && self.take("!!") {
                named.1 = Some(format!("tag:yaml.org,2002:{}", self.until(ends)));
            } else if named.1.is_none() && self.peek() == Some('!') {
                named.1 = Some(self.until(ends).to_owned());
            } else {
                return named;
            }
            if !self.take(" ") {
                return named;
            }
        }
    }

    /// A node inside a block collection whose entries are at column `parent`. With
    /// `compact` a collection may begin on this line.
    fn block_node(&mut self, parent: isize, compact: bool) {
        if compact && (self.at_indicator('-') || self.at_indicator('?') || self.at_implicit_key()) {
            return self.block_collection((None, None));
        }
        let named = self.named(false);
        if self.take("\n") {
            // The entries are on the next lines, or the node is empty.
            let line = self.at;
            self.until(|c| c != ' ');
            let column = self.column();
            let sequence = !compact && self.at_indicator('-');
            if !self.at_boundary() && (column > parent || (column == parent && sequence)) {
                self.block_collection(named);
            } else {
                self.at = line;
                self.scalar(named, "", true);
            }
            return;
        }
        if matches!(self.peek(), Some('|' | '>')) {
            return self.block_scalar(named, parent);
        }
        self.flow_node(named, parent, false);
        self.expect("\n");
    }

    /// Whether an implicit key [193] and its `:` begin here.
    fn at_implicit_key(&mut self) -> bool {
        let start = self.at;
        let seen = self.seen.len();
        let line = self.rest().lines().next().unwrap_or_default();
        let found = !line.starts_with(['|', '>']) && line.contains(':') && self.implicit_key();
        self.at = start;
        self.seen.truncate(seen);
        found
    }

    fn implicit_key(&mut self) -> bool {
        let start = self.at;
        let named = self.named(false);
        if self.at_indicator(':') {
            self.scalar(named, "", true);
        } else {
            match self.peek() {
                None | Some('\n' | '|' | '>' | '[' | '{') => return false,
                _ => self.flow_node(named, isize::MAX, false),
            }
        }
        let key = &self.text[start..self.at];
        let spaced = self.rest().starts_with(" :");
        if key.contains('\n') || key.chars().count() + usize::from(spaced) > 1024 {
            return false;
        }
        self.take(" ");
        self.at_indicator(':')
    }

    fn block_collection(&mut self, named: Named) {
        let column = self.column();
        if self.at_indicator('-') {
            self.seen.push(Seen::Sequence(named));
            loop {
                self.entry("-", column);
                let line = self.at;
                if !self.at_column(column) || !self.at_indicator('-') {
                    self.at = line;
                    break;
                }
            }
        } else {
            self.seen.push(Seen::Mapping(named));
            loop {
                if self.at_indicator('?') {
                    self.entry("?", column);
                    assert!(self.at_column(column), "a key without a value");
                    self.entry(":", column);
                } else {
                    assert!(self.implicit_key(), "no key at {:?}", self.rest());
                    self.expect(":");
                    self.take(" ");
                    self.block_node(column, false);
                }
                let line = self.at;
                if !self.at_column(column) || self.at_indicator('-') {
                    self.at = line;
                    break;
                }
            }
        }
        self.seen.push(Seen::End);
    }

    fn entry(&mut self, indicator: &str, column: isize) {
        self.expect(indicator);
        self.take(" ");
        self.block_node(column, true);
    }

    /// Productions 162 to 182.
    fn block_scalar(&mut self, named: Named, parent: isize) {
        let folded = self.peek() == Some('>');
        self.at += 1;
        let header = self.until(|c| c == '\n');
        self.expect("\n");
        let digit = header.trim_end_matches(['-', '+']);
        let mut indent = digit.parse().ok().map(|digit: isize| parent + digit);
        let mut value = String::new();
        let mut empty = 0;
        // Whether the last line with content begins with text.
        let mut last = None;
        while !self.at_boundary() {
            let line = self.rest().split('\n').next().unwrap();
            let spaces = isize::try_from(line.len() - line.trim_start_matches(' ').len()).unwrap();
            if line.is_empty() {
                empty += 1;
                self.at += 1;
                continue;
            }
            let indent = *indent.get_or_insert(spaces);
            if indent <= parent || spaces < indent {
                break;
            }
            let line = &line[usize::try_from(indent).unwrap()..];
            let is_text = !line.starts_with([' ', '\t']);
            let breaks = empty + usize::from(last.is_some());
            if folded && last == Some(true) && is_text {
                if breaks == 1 {
                    value.push(' ');
                }
                value.extend(std::iter::repeat_n('\n', breaks - 1));
            } else {
                value.extend(std::iter::repeat_n('\n', breaks));
            }
            value.push_str(line);
            last = Some(is_text);
            empty = 0;
            self.at += usize::try_from(indent).unwrap() + line.len();
            self.expect("\n");
        }
        let breaks = empty + usize::from(last.is_some());
        value.extend(std::iter::repeat_n(
            '\n',
            match header.chars().last() {
                Some('-') => 0,
                Some('+') => breaks,
                _ => breaks.min(1),
            },
        ));
        self.scalar(named, &value, false);
    }

    /// A flow node after its properties. Its further lines are deeper than `parent`.
    fn flow_node(&mut self, named: Named, parent: isize, flow: bool) {
        if self.take("*") {
            assert_eq!(named, (None, None), "properties of an alias");
            let name = self.until(|c| is_edge(Some(c)) || (flow && FLOW_INDICATORS.contains(&c)));
            self.seen.push(Seen::Alias(name.to_owned()));
        } else if self.take("[") {
            self.seen.push(Seen::Sequence(named));
            while !self.take("]") {
                // An entry has content or properties [139].
                assert!(!self.at_empty_node(), "an empty entry: {:?}", self.rest());
                self.flow_entry(parent);
                self.separator("]");
            }
            self.seen.push(Seen::End);
        } else if self.take("{") {
            self.seen.push(Seen::Mapping(named));
            while !self.take("}") {
                let explicit = self.at_indicator('?') && self.take("? ");
                let start = self.at;
                self.flow_entry(parent);
                let key = &self.text[start..self.at];
                assert!(explicit || (!key.contains('\n') && key.chars().count() <= 1024));
                self.take(" ");
                self.expect(": ");
                self.flow_entry(parent);
                self.separator("}");
            }
            self.seen.push(Seen::End);
        } else if self.take("\"") {
            let value = self.double_quoted();
            self.scalar(named, &value, false);
        } else if self.take("'") {
            let start = self.at;
            loop {
                self.until(|c| c == '\'');
                if !self.take("''") {
                    break;
                }
            }
            let raw = &self.text[start..self.at];
            self.expect("'");
            check_lines(raw, parent);
            self.scalar(named, &fold(raw).replace("''", "'"), false);
        } else {
            let raw = self.plain(parent, flow);
            self.scalar(named, &fold(raw), true);
        }
    }

    fn at_empty_node(&self) -> bool {
        matches!(self.peek(), Some(',' | ']' | '}')) || self.at_indicator(':')
    }

    fn flow_entry(&mut self, parent: isize) {
        let named = self.named(true);
        if self.at_empty_node() {
            self.scalar(named, "", true);
        } else {
            self.flow_node(named, parent, true);
        }
    }

    fn separator(&mut self, close: &str) {
        assert!(
            self.take(", ") || self.rest().starts_with(close),
            "{:?}",
            self.rest()
        );
    }

    fn double_quoted(&mut self) -> String {
        let mut value = String::new();
        loop {
            value.push_str(self.until(|c| c == '"' || c == '\\' || c == '\n'));
            if self.take("\"") {
                return value;
            }
            self.expect("\\");
            let escape = self.peek().unwrap();
            self.at += 1;
            let digits = match escape {
                'x' => 2,
                'u' => 4,
                'U' => 8,
                _ => 0,
            };
            value.push(match escape {
                '0' => '\0',
                'a' => '\u{7}',
                'b' => '\u{8}',
                't' => '\t',
                'n' => '\n',
                'v' => '\u{B}',
                'f' => '\u{C}',
                'r' => '\r',
                'e' => '\u{1B}',
                '"' | '\\' | '/' | ' ' => escape,
                'N' => '\u{85}',
                '_' => '\u{A0}',
                'L' => '\u{2028}',
                'P' => '\u{2029}',
                _ => {
                    let code = u32::from_str_radix(&self.rest()[..digits], 16).unwrap();
                    self.at += digits;
                    char::from_u32(code).unwrap()
                }
            });
        }
    }

    /// Productions 126 to 135.
    fn plain(&mut self, parent: isize, flow: bool) -> &'a str {
        let rest = self.rest();
        let first = rest.chars().next().unwrap();
        let second = rest[first.len_utf8()..].chars().next();
        let ends = |next: Option<char>| {
            is_edge(next) || (flow && next.is_some_and(|c| FLOW_INDICATORS.contains(&c)))
        };
        assert!(
            !(",[]{}#&*!|>'\"%@` \t\n".contains(first) || ("-?:".contains(first) && ends(second))),
            "a plain scalar at {rest:?}"
        );
        let mut end = first.len_utf8();
        let mut last = first;
        let mut chars = rest.char_indices().skip(1).peekable();
        while let Some((at, each)) = chars.next() {
            let next = chars.peek().map(|&(_, next)| next);
            let stop = match each {
                ':' => ends(next),
                '#' => is_edge(Some(last)),
                '\n' => {
                    // A deeper line goes on with the scalar, empty lines between or not.
                    let after = rest[at..].trim_start_matches('\n');
                    let marker = is_marker(after);
                    let spaces = after.len() - after.trim_start_matches(' ').len();
                    after.is_empty() || marker || isize::try_from(spaces).unwrap() <= parent
                }
                _ => flow && FLOW_INDICATORS.contains(&each),
            };
            if stop {
                break;
            }
            if !is_edge(Some(each)) {
                end = at + each.len_utf8();
            }
            last = each;
        }
        let raw = &rest[..end];
        self.at += end;
        raw
    }
}

/// The further lines of a quoted scalar are deeper than the parent [69].
fn check_lines(raw: &str, parent: isize) {
    // The caller that looks for a key refuses further lines itself.
    if parent == isize::MAX {
        return;
    }
    for line in raw.split('\n').skip(1).filter(|line| !line.is_empty()) {
        let spaces = line.len() - line.trim_start_matches(' ').len();
        assert!(isize::try_from(spaces).unwrap() > parent, "{raw:?}");
    }
}
