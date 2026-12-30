// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Cause, CompileError, Field, Id, Label, Limits, Node, Occurrence, Schema, Type, Vec};
type Result<T> = core::result::Result<T, CompileError>;
const MAX: i128 = u64::MAX as i128;
const DEPTH: usize = 32;
struct Parser<'a> {
    source: &'a str,
    at: usize,
    left: usize,
    schema: Schema<'a>,
}

impl<'a> Schema<'a> {
    /// Compile definitions in dependency order. References must name an
    /// earlier rule. Choices require disjoint initial event classes.
    ///
    /// # Errors
    /// Report malformed or unsupported constructs, ambiguity and resource
    /// exhaustion with byte offsets into the schema.
    pub fn compile(source: &'a str, limits: Limits) -> Result<Self> {
        if source.len() > limits.bytes {
            return Err(CompileError {
                offset: limits.bytes,
                cause: Cause::Limit,
            });
        }
        let mut p = Parser {
            source,
            at: 0,
            left: limits.nodes,
            schema: Self {
                nodes: Vec::new(),
                rules: Vec::new(),
            },
        };
        while !p.rest().is_empty() {
            let start = p.at;
            let name = p.name()?;
            if p.schema.rule(name).is_some() || builtin(name).is_some() {
                return Err(CompileError {
                    offset: start,
                    cause: Cause::Ambiguous,
                });
            }
            p.need("=")?;
            let id = p.expression(0)?;
            p.charge()?;
            p.schema
                .rules
                .try_reserve(1)
                .map_err(|_error| p.error(Cause::Allocation))?;
            p.schema.rules.push((name, id));
        }
        if p.schema.rules.is_empty() {
            return Err(p.error(Cause::Syntax));
        }
        Ok(p.schema)
    }
}

fn builtin(name: &str) -> Option<Type<'static>> {
    Some(match name {
        "uint" => Type::Integer(0, MAX),
        "nint" => Type::Integer(!MAX, -1),
        "int" => Type::Integer(!MAX, MAX),
        "bool" => Type::Bool(None),
        "true" | "false" => Type::Bool(Some(name == "true")),
        "null" | "nil" => Type::Null,
        "float" => Type::Float,
        "tstr" => Type::Text(None),
        "bstr" => Type::Bytes(None),
        _ => return None,
    })
}

impl<'a> Parser<'a> {
    fn error(&self, cause: Cause) -> CompileError {
        CompileError {
            cause,
            offset: self.at,
        }
    }
    fn charge(&mut self) -> Result<()> {
        self.left = self
            .left
            .checked_sub(1)
            .ok_or_else(|| self.error(Cause::Limit))?;
        Ok(())
    }
    fn rest(&mut self) -> &'a str {
        loop {
            let s = self
                .source
                .get(self.at..)
                .unwrap_or_default()
                .trim_start_matches([' ', '\r', '\n', '\t']);
            self.at = self.source.len() - s.len();
            if !s.starts_with(';') {
                return s;
            }
            self.at += s.find('\n').unwrap_or(s.len());
        }
    }
    fn eat(&mut self, s: &str) -> bool {
        if !self.rest().starts_with(s) {
            return false;
        }
        self.at += s.len();
        true
    }
    fn need(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.error(Cause::Syntax))
        }
    }
    fn name(&mut self) -> Result<&'a str> {
        let s = self.rest();
        if !s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            return Err(self.error(Cause::Syntax));
        }
        let n = s
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            .count();
        self.at += n;
        s.get(..n)
            .filter(|name| !name.ends_with('-'))
            .ok_or_else(|| self.error(Cause::Syntax))
    }
    fn unsigned(&mut self) -> Result<u64> {
        let s = self.rest();
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        if n > 1 && s.starts_with('0') {
            return Err(self.error(Cause::Syntax));
        }
        let value = s
            .get(..n)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| self.error(Cause::Syntax))?;
        self.at += n;
        Ok(value)
    }
    fn integer(&mut self) -> Result<i128> {
        let neg = self.eat("-");
        if neg
            && !self
                .source
                .as_bytes()
                .get(self.at)
                .is_some_and(u8::is_ascii_digit)
        {
            return Err(self.error(Cause::Syntax));
        }
        let n = i128::from(self.unsigned()?);
        Ok(if neg { -n } else { n })
    }
    fn text(&mut self) -> Result<&'a str> {
        self.need("\"")?;
        let s = self
            .source
            .get(self.at..)
            .ok_or_else(|| self.error(Cause::Syntax))?;
        let (literal, _) = s.split_once('"').ok_or_else(|| self.error(Cause::Syntax))?;
        if literal.contains('\\') || literal.chars().any(char::is_control) {
            return Err(self.error(Cause::Syntax));
        }
        self.at += literal.len() + 1;
        Ok(literal)
    }

    fn node(&mut self, value: Type<'a>) -> Result<Id> {
        self.charge()?;
        let nodes = &self.schema.nodes;
        let mut height = 1;
        let mask = match &value {
            Type::Integer(a, b) => u16::from(*b >= 0) | (u16::from(*a < 0) << 1),
            Type::Bytes(_) => 4,
            Type::Text(_) | Type::Literal(_) => 8,
            Type::Bool(_) => 16,
            Type::Null => 32,
            Type::Float => 64,
            Type::Array(fields) | Type::Map(fields) => {
                height += fields
                    .iter()
                    .map(|f| nodes[f.value.0].height)
                    .max()
                    .unwrap_or(0);
                if matches!(value, Type::Array(_)) {
                    128
                } else {
                    256
                }
            }
            Type::Tag(_, child) => {
                height += nodes[child.0].height;
                512
            }
            Type::Choice(a, b) => {
                let (l, r) = (&nodes[a.0], &nodes[b.0]);
                if l.mask & r.mask != 0 {
                    return Err(self.error(Cause::Ambiguous));
                }
                height += l.height.max(r.height);
                l.mask | r.mask
            }
        };
        if height > DEPTH {
            return Err(self.error(Cause::Limit));
        }
        let id = Id(nodes.len());
        self.schema
            .nodes
            .try_reserve(1)
            .map_err(|_error| self.error(Cause::Allocation))?;
        self.schema.nodes.push(Node {
            value,
            mask,
            height,
        });
        Ok(id)
    }

    fn expression(&mut self, depth: usize) -> Result<Id> {
        if depth >= DEPTH {
            return Err(self.error(Cause::Limit));
        }
        let mut id = self.atom(depth)?;
        while self.eat("/") {
            let right = self.atom(depth)?;
            id = self.node(Type::Choice(id, right))?;
        }
        Ok(id)
    }
    fn atom(&mut self, depth: usize) -> Result<Id> {
        let value = if self.eat("[") {
            Type::Array(self.fields(false, depth)?)
        } else if self.eat("{") {
            Type::Map(self.fields(true, depth)?)
        } else if self.eat("#") {
            let Some(rest) = self
                .source
                .get(self.at..)
                .and_then(|s| s.strip_prefix("6."))
            else {
                return Err(self.error(Cause::Syntax));
            };
            if !rest.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                return Err(self.error(Cause::Syntax));
            }
            self.at += 2;
            let tag = self.unsigned()?;
            self.need("(")?;
            let value = self.expression(depth + 1)?;
            self.need(")")?;
            Type::Tag(tag, value)
        } else if self.rest().starts_with('"') {
            Type::Literal(self.text()?)
        } else if self
            .rest()
            .starts_with(|c: char| c.is_ascii_digit() || c == '-')
        {
            let lo = self.integer()?;
            let hi = if self.eat("..") { self.integer()? } else { lo };
            if hi < lo {
                return Err(self.error(Cause::Syntax));
            }
            Type::Integer(lo, hi)
        } else {
            let name = self.name()?;
            let Some(mut ty) = builtin(name) else {
                return self.schema.rule(name).ok_or(CompileError {
                    offset: self.at - name.len(),
                    cause: Cause::Unknown,
                });
            };
            let end = self.at;
            if self.eat(".size") {
                if self.at == end + 5
                    || self
                        .source
                        .as_bytes()
                        .get(self.at)
                        .is_some_and(u8::is_ascii_digit)
                {
                    return Err(self.error(Cause::Syntax));
                }
                let n =
                    usize::try_from(self.unsigned()?).map_err(|_error| self.error(Cause::Limit))?;
                ty = match ty {
                    Type::Bytes(_) => Type::Bytes(Some(n)),
                    Type::Text(_) => Type::Text(Some(n)),
                    Type::Integer(0, _) if n <= 8 => Type::Integer(0, (1i128 << (n * 8)) - 1),
                    _ => return Err(self.error(Cause::Syntax)),
                };
            }
            ty
        };
        self.node(value)
    }

    fn fields(&mut self, map: bool, depth: usize) -> Result<Vec<Field<'a>>> {
        let end = if map { "}" } else { "]" };
        let mut fields = Vec::<Field<'a>>::new();
        while !self.eat(end) {
            if fields.len() == 64 {
                return Err(self.error(Cause::Limit));
            }
            if !map
                && fields
                    .last()
                    .is_some_and(|f| f.occurrence != Occurrence::One)
            {
                return Err(self.error(Cause::Ambiguous));
            }
            let occurrence = if self.eat("?") {
                Occurrence::Optional
            } else if !map && self.eat("*") {
                Occurrence::Many
            } else if !map && self.eat("+") {
                Occurrence::Some
            } else {
                Occurrence::One
            };
            let label = if map {
                let value = if self.rest().starts_with('"') {
                    Label::Text(self.text()?)
                } else if self.rest().starts_with(|c: char| c.is_ascii_digit()) {
                    Label::Number(self.unsigned()?)
                } else {
                    Label::Text(self.name()?)
                };
                if fields.iter().any(|f| f.label == Some(value)) {
                    return Err(self.error(Cause::Ambiguous));
                }
                self.need(":")?;
                Some(value)
            } else {
                None
            };
            let value = self.expression(depth + 1)?;
            self.charge()?;
            fields
                .try_reserve(1)
                .map_err(|_error| self.error(Cause::Allocation))?;
            fields.push(Field {
                label,
                value,
                occurrence,
            });
            if !self.eat(",") {
                self.need(end)?;
                break;
            }
        }
        Ok(fields)
    }
}
