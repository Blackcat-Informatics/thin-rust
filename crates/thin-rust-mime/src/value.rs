// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The bodies of Content-Type and Content-Transfer-Encoding (RFC 2045,
//! sections 5.1 and 6.1), with the comments and quoted strings of RFC 5322.

use crate::ValueError;

/// Splits a structured field body into tokens and quoted strings.
#[derive(Clone, Copy, Debug)]
struct Lexer<'a> {
    text: &'a [u8],
    at: usize,
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    const fn unexpected(&self) -> ValueError {
        ValueError::Unexpected { offset: self.at }
    }

    /// Skips the CRLF of a fold, which white space must follow.
    fn skip_fold(&mut self) -> bool {
        let fold = matches!(
            self.text.get(self.at..self.at + 3),
            Some([b'\r', b'\n', b' ' | b'\t'])
        );
        if fold {
            self.at += 2;
        }
        fold
    }

    /// Skips white space, folds and comments.
    fn skip_space(&mut self) -> Result<(), ValueError> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t') => self.at += 1,
                Some(b'(') => self.skip_comment()?,
                Some(b'\r') if self.skip_fold() => {}
                _ => return Ok(()),
            }
        }
    }

    /// Skips a backslash and the byte that it quotes. Unfolding comes first, so
    /// a fold between the two is skipped. Only US-ASCII can be quoted.
    fn skip_pair(&mut self) -> Result<(), ValueError> {
        self.at += 1;
        self.skip_fold();
        match self.peek() {
            Some(byte) if !byte.is_ascii() => return Err(self.unexpected()),
            Some(_) => self.at += 1,
            // The comment or the string is then left open.
            None => {}
        }
        Ok(())
    }

    /// Skips a comment, which may hold others.
    fn skip_comment(&mut self) -> Result<(), ValueError> {
        let offset = self.at;
        let mut depth = 0_usize;
        while let Some(byte) = self.peek() {
            match byte {
                b'\r' if self.skip_fold() => {}
                b'\r' | b'\n' | 0 | 0x80.. => return Err(self.unexpected()),
                b'\\' => self.skip_pair()?,
                b'(' => {
                    depth += 1;
                    self.at += 1;
                }
                b')' => {
                    depth -= 1;
                    self.at += 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                _ => self.at += 1,
            }
        }
        Err(ValueError::UnclosedComment { offset })
    }

    fn token(&mut self) -> Result<&'a [u8], ValueError> {
        let rest = &self.text[self.at..];
        let len = rest
            .iter()
            .position(|&byte| !is_token(byte))
            .unwrap_or(rest.len());
        if len == 0 {
            return Err(self.unexpected());
        }
        self.at += len;
        Ok(&rest[..len])
    }

    fn expect(&mut self, byte: u8) -> Result<(), ValueError> {
        if self.peek() != Some(byte) {
            return Err(self.unexpected());
        }
        self.at += 1;
        Ok(())
    }

    fn value(&mut self) -> Result<Value<'a>, ValueError> {
        if self.peek() != Some(b'"') {
            let raw = self.token()?;
            return Ok(Value { raw, quoted: false });
        }
        let offset = self.at;
        self.at += 1;
        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    let raw = &self.text[offset + 1..self.at];
                    self.at += 1;
                    return Ok(Value { raw, quoted: true });
                }
                b'\r' if self.skip_fold() => {}
                b'\r' | b'\n' | 0 | 0x80.. => return Err(self.unexpected()),
                b'\\' => self.skip_pair()?,
                _ => self.at += 1,
            }
        }
        Err(ValueError::UnclosedString { offset })
    }

    /// Reads one `; attribute = value`, or nothing at the end of the text.
    fn parameter(&mut self) -> Result<Option<Parameter<'a>>, ValueError> {
        self.skip_space()?;
        if self.at == self.text.len() {
            return Ok(None);
        }
        self.expect(b';')?;
        self.skip_space()?;
        let name = self.token()?;
        self.skip_space()?;
        self.expect(b'=')?;
        self.skip_space()?;
        let value = self.value()?;
        Ok(Some(Parameter { name, value }))
    }
}

/// A token character of RFC 2045: printable ASCII other than space and the
/// `tspecials`.
fn is_token(byte: u8) -> bool {
    byte.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?=".contains(&byte)
}

/// The value of a parameter, as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value<'a> {
    raw: &'a [u8],
    quoted: bool,
}

impl<'a> Value<'a> {
    /// The bytes as written, without the quotes of a quoted string.
    #[must_use]
    pub const fn raw(self) -> &'a [u8] {
        self.raw
    }

    /// The bytes that the value stands for. In a quoted string this removes each
    /// backslash that quotes a byte and the CRLF of each fold.
    pub fn bytes(self) -> impl Iterator<Item = u8> + Clone + 'a {
        let mut rest = self.raw;
        core::iter::from_fn(move || {
            if self.quoted {
                // The reader accepted a CR alone only as the start of a fold.
                if let [b'\r', b'\n', tail @ ..] = rest {
                    rest = tail;
                }
                if let [b'\\', tail @ ..] = rest {
                    rest = match tail {
                        // The fold goes first, and the backslash quotes what follows.
                        [b'\r', b'\n', after @ ..] if matches!(after, [b' ' | b'\t', ..]) => after,
                        _ => tail,
                    };
                }
            }
            let (&byte, tail) = rest.split_first()?;
            rest = tail;
            Some(byte)
        })
    }
}

/// One parameter of a Content-Type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameter<'a> {
    /// The attribute. Compare it without regard to letter case.
    pub name: &'a [u8],
    /// The value.
    pub value: Value<'a>,
}

/// The parameters of a Content-Type, in the order written.
#[derive(Clone, Debug)]
pub struct Parameters<'a>(Lexer<'a>);

impl<'a> Iterator for Parameters<'a> {
    type Item = Parameter<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        // `ContentType::parse` has read every parameter without a refusal.
        self.0.parameter().ok().flatten()
    }
}

/// The body of a Content-Type field.
#[derive(Clone, Copy, Debug)]
pub struct ContentType<'a> {
    kind: &'a [u8],
    subtype: &'a [u8],
    parameters: Lexer<'a>,
}

impl<'a> ContentType<'a> {
    /// Reads a field body, folds and comments included, and checks all of it.
    /// The grammar is that of US-ASCII, so a byte above 127 is refused also in a
    /// comment or a quoted string. A NUL there is accepted only after a backslash.
    ///
    /// # Errors
    ///
    /// Returns the first refusal, with its offset in `body`.
    pub fn parse(body: &'a [u8]) -> Result<Self, ValueError> {
        let mut lexer = Lexer { text: body, at: 0 };
        lexer.skip_space()?;
        let kind = lexer.token()?;
        lexer.skip_space()?;
        lexer.expect(b'/')?;
        lexer.skip_space()?;
        let subtype = lexer.token()?;
        let parameters = lexer;
        while lexer.parameter()?.is_some() {}
        Ok(Self {
            kind,
            subtype,
            parameters,
        })
    }

    /// The type and the subtype as written.
    #[must_use]
    pub const fn names(&self) -> (&'a [u8], &'a [u8]) {
        (self.kind, self.subtype)
    }

    /// Whether the type and the subtype are these, in any letter case.
    #[must_use]
    pub fn is(&self, kind: &str, subtype: &str) -> bool {
        self.kind.eq_ignore_ascii_case(kind.as_bytes())
            && self.subtype.eq_ignore_ascii_case(subtype.as_bytes())
    }

    /// The parameters in the order written.
    #[must_use]
    pub const fn parameters(&self) -> Parameters<'a> {
        Parameters(self.parameters)
    }

    /// The boundary of a multipart: 1 to 70 of the characters that RFC 2046
    /// allows, not ending with a space, and given once.
    pub(crate) fn boundary(&self) -> Option<Value<'a>> {
        let mut found = self
            .parameters()
            .filter(|parameter| parameter.name.eq_ignore_ascii_case(b"boundary"));
        let value = found.next()?.value;
        let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"'()+_,-./:=? ".contains(&byte);
        let valid = found.next().is_none()
            && value.bytes().all(allowed)
            && value.bytes().last().is_some_and(|byte| byte != b' ')
            && value.bytes().count() <= 70;
        valid.then_some(value)
    }

    pub(crate) fn is_multipart(&self) -> bool {
        self.kind.eq_ignore_ascii_case(b"multipart")
    }
}

/// Reads the body of a Content-Transfer-Encoding field and returns its token.
/// Compare it without regard to letter case.
///
/// # Errors
///
/// Returns the first refusal, with its offset in `body`.
pub fn transfer_encoding(body: &[u8]) -> Result<&[u8], ValueError> {
    let mut lexer = Lexer { text: body, at: 0 };
    lexer.skip_space()?;
    let token = lexer.token()?;
    lexer.skip_space()?;
    if lexer.at < body.len() {
        return Err(lexer.unexpected());
    }
    Ok(token)
}
