// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Incremental reading of a single CBOR string.
use crate::{Error, Kind, Options, Profile, Status, head::size, read::argument};

/// A provisional part of a byte or text string. Transport boundaries can
/// split a chunk. Each text fragment contains complete Unicode scalars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fragment<'a> {
    /// Bytes of a byte string.
    Bytes(&'a [u8]),
    /// UTF-8 text.
    Text(&'a str),
}

/// Read one definite or chunked string without retaining the body. A call
/// after an error is invalid. Finish before publishing the result.
#[derive(Debug)]
pub struct Fragments {
    options: Options,
    head: [u8; 9],
    used: usize,
    major: u8,
    indefinite: bool,
    remaining: u64,
    at: usize,
    done: bool,
    carry: [u8; 4],
    held: usize,
}
impl Fragments {
    /// Apply the profile and input limit to the whole string.
    #[must_use]
    pub fn new(options: Options) -> Self {
        Self {
            options,
            head: [0; 9],
            used: 0,
            major: 0,
            indefinite: false,
            remaining: 0,
            at: 0,
            done: false,
            carry: [0; 4],
            held: 0,
        }
    }

    /// Deliver fragments valid for the duration of each callback.
    ///
    /// # Errors
    /// Refuse invalid heads, non-string values, malformed UTF-8, excess input
    /// and bytes after the end of the string.
    pub fn feed(
        &mut self,
        mut bytes: &[u8],
        mut emit: impl FnMut(Fragment<'_>),
    ) -> Result<Status, Error> {
        if bytes.len() > self.options.limits.input - self.at {
            return Err(Error {
                kind: Kind::Input,
                offset: self.options.limits.input,
            });
        }
        while let Some((&byte, tail)) = bytes.split_first() {
            if self.done {
                return Err(Error {
                    kind: Kind::Trailing,
                    offset: self.at,
                });
            }
            if self.remaining == 0 {
                self.head[self.used] = byte;
                self.used += 1;
                self.at += 1;
                bytes = tail;
                self.parse_head()?;
            } else {
                let count = bytes
                    .len()
                    .min(usize::try_from(self.remaining).unwrap_or(usize::MAX));
                let (part, rest) = bytes.split_at(count);
                if self.major == 2 {
                    emit(Fragment::Bytes(part));
                } else {
                    self.text(part, &mut emit)?;
                }
                self.remaining -= count as u64;
                self.at += count;
                bytes = rest;
                if self.remaining == 0 {
                    if self.held != 0 {
                        return Err(Error {
                            kind: Kind::Utf8,
                            offset: self.at - self.held,
                        });
                    }
                    self.done = !self.indefinite;
                }
            }
        }
        Ok(if self.done {
            Status::Boundary
        } else {
            Status::Incomplete
        })
    }

    fn parse_head(&mut self) -> Result<(), Error> {
        let offset = self.at - self.used;
        let refuse = |kind| Error { kind, offset };
        let byte = self.head[0];
        if byte == 0xff && self.indefinite {
            self.done = true;
            return Ok(());
        }
        let (major, info) = (byte >> 5, byte & 31);
        if self.indefinite && (major != self.major || info == 31) {
            return Err(refuse(Kind::Chunk));
        }
        if !matches!(major, 2 | 3) {
            return Err(refuse(Kind::Order));
        }
        self.major = major;
        let strict = self.options.profile == Profile::Deterministic;
        if info == 31 {
            if strict {
                return Err(refuse(Kind::Indefinite));
            }
            self.indefinite = true;
        } else {
            if info > 27 {
                return Err(refuse(Kind::Additional));
            }
            let Some((_, length, end)) = argument(&self.head[..self.used], 1, info) else {
                return Ok(());
            };
            if strict && size(length) != end as u64 {
                return Err(refuse(Kind::NonShortest));
            }
            self.remaining = length;
            self.done = length == 0 && !self.indefinite;
        }
        self.used = 0;
        Ok(())
    }

    fn text(&mut self, mut bytes: &[u8], emit: &mut impl FnMut(Fragment<'_>)) -> Result<(), Error> {
        let mut at = self.at;
        let offset = at - self.held;
        while self.held != 0 {
            let Some((&byte, tail)) = bytes.split_first() else {
                return Ok(());
            };
            self.carry[self.held] = byte;
            self.held += 1;
            at += 1;
            bytes = tail;
            match core::str::from_utf8(&self.carry[..self.held]) {
                Ok(text) => {
                    emit(Fragment::Text(text));
                    self.held = 0;
                }
                Err(error) if error.error_len().is_some() => {
                    return Err(Error {
                        kind: Kind::Utf8,
                        offset,
                    });
                }
                Err(_) => {}
            }
        }
        match core::str::from_utf8(bytes) {
            Ok(text) => {
                if !text.is_empty() {
                    emit(Fragment::Text(text));
                }
            }
            Err(error) => {
                let n = error.valid_up_to();
                let invalid = Error {
                    kind: Kind::Utf8,
                    offset: at + n,
                };
                if error.error_len().is_some() {
                    return Err(invalid);
                }
                if n != 0 {
                    emit(Fragment::Text(
                        core::str::from_utf8(&bytes[..n]).map_err(|_error| invalid)?,
                    ));
                }
                self.held = bytes.len() - n;
                self.carry[..self.held].copy_from_slice(&bytes[n..]);
            }
        }
        Ok(())
    }

    /// Signal final EOF.
    ///
    /// # Errors
    /// Return truncation for an unfinished head, body or chunk sequence.
    pub fn finish(self) -> Result<(), Error> {
        if self.done {
            Ok(())
        } else {
            Err(Error {
                kind: Kind::Truncated,
                offset: self.at,
            })
        }
    }
}
