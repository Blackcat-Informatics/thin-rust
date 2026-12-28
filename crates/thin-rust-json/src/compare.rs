// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Error, Event, Kind, Limits, Mode, Options, Reader, format};
use alloc::{borrow::Cow, string::String, vec::Vec};

use core::fmt::Write as _;

enum Slot<'a> {
    Key(Option<Cow<'a, str>>),
    Index(usize),
}

fn advance(path: &mut [Slot<'_>]) {
    match path.last_mut() {
        Some(Slot::Index(i)) => *i += 1,
        Some(Slot::Key(key)) => *key = None,
        None => {}
    }
}

fn pointer(path: &[Slot<'_>]) -> Result<String, Error> {
    let mut result = String::new();
    let allocation = Error {
        kind: Kind::Allocation,
        offset: 0,
    };
    for slot in path {
        match slot {
            Slot::Key(None) => (),
            Slot::Key(Some(key)) => {
                let extra = key.bytes().filter(|&b| matches!(b, b'~' | b'/')).count();
                result
                    .try_reserve(1 + key.len() + extra)
                    .map_err(|_allocation| allocation)?;
                result.push('/');
                for ch in key.chars() {
                    match ch {
                        '~' => result.push_str("~0"),
                        '/' => result.push_str("~1"),
                        _ => result.push(ch),
                    }
                }
            }
            Slot::Index(i) => {
                result
                    .try_reserve(2 + i.checked_ilog10().unwrap_or(0) as usize)
                    .map_err(|_allocation| allocation)?;
                write!(&mut result, "/{i}").map_err(|_format| allocation)?;
            }
        }
    }
    Ok(result)
}

/// Find the first mismatch after formatting both documents. Return an
/// RFC 6901 pointer, choosing the expected key when names differ. An empty
/// pointer identifies the root, including differences only in wire spelling.
/// Duplicate names share a pointer. Equal documents return [None].
///
/// # Errors
/// Return the first formatting or reader error, checking expected first.
pub fn first_difference(
    expected: &str,
    actual: &str,
    options: Options<'_>,
) -> Result<Option<String>, Error> {
    fn prepare<'a>(input: &'a str, options: Options<'_>) -> Result<Cow<'a, str>, Error> {
        if options.mode == Mode::Exact {
            Reader::text(input, options.limits)?
                .exact(options)
                .map(Cow::Borrowed)
        } else {
            format(input, options).map(Cow::Owned)
        }
    }
    let left = prepare(expected, options)?;
    if expected == actual {
        return Ok(None);
    }
    let right = prepare(actual, options)?;
    if left == right {
        return Ok(None);
    }
    let limits = Limits {
        input: options.limits.output,
        ..options.limits
    };
    let mut a = Reader::text(&left, limits)?;
    let mut b = Reader::text(&right, limits)?;
    let mut path = Vec::new();
    loop {
        let x = a.next_event()?;
        let y = b.next_event()?;
        if x != y {
            if let (
                Some(Slot::Key(key)),
                (Some(Event::Key(name)), _) | (_, Some(Event::Key(name))),
            ) = (path.last_mut(), (x, y))
            {
                *key = Some(name);
            }
            return pointer(&path).map(Some);
        }
        if matches!(x, Some(Event::BeginArray | Event::BeginObject)) {
            path.try_reserve(1).map_err(|_allocation| Error {
                kind: Kind::Allocation,
                offset: a.position(),
            })?;
        }
        match x {
            Some(Event::BeginArray) => path.push(Slot::Index(0)),
            Some(Event::BeginObject) => path.push(Slot::Key(None)),
            Some(Event::Key(name)) => {
                if let Some(Slot::Key(key)) = path.last_mut() {
                    *key = Some(name);
                }
            }
            Some(Event::EndArray | Event::EndObject) => {
                path.pop();
                advance(&mut path);
            }
            Some(_) => advance(&mut path),
            None => return Ok(Some(String::new())),
        }
    }
}
