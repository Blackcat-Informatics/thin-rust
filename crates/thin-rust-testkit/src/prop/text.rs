// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded inputs for parsers that accept a string. A size counts encoded
//! bytes for [`utf8`] and [`ascii`], and whole parts for [`fragments`].

use std::borrow::Cow;

use super::collection::{SizeRange, Sizer};
use super::{Choices, Invalid, Strategy};

/// A string generator for [`super::Runner::run_text`] or an owned [`Strategy`].
#[derive(Clone, Debug)]
pub struct Text<'a> {
    size: SizeRange,
    alphabet: Alphabet<'a>,
}

#[derive(Clone, Debug)]
enum Alphabet<'a> {
    Ascii,
    Unicode,
    Parts(Cow<'a, [&'a str]>),
}

/// Generate valid UTF-8 with a uniform byte length in `size`. The alphabet
/// mixes ASCII, control characters, scalar boundaries and every scalar that
/// fits the space left. Shrinking aims for the minimum byte length and NULs.
///
/// # Panics
///
/// If the size range is empty.
pub fn utf8(size: impl Into<SizeRange>) -> Text<'static> {
    Text {
        size: size.into(),
        alphabet: Alphabet::Unicode,
    }
}

/// Generate ASCII including controls, with a uniform byte length in `size`.
///
/// # Panics
///
/// If the size range is empty.
pub fn ascii(size: impl Into<SizeRange>) -> Text<'static> {
    Text {
        size: size.into(),
        alphabet: Alphabet::Ascii,
    }
}

/// Concatenate a uniform count in `size` of independently selected `parts`.
/// Shrinking favors fewer fragments and earlier entries.
///
/// # Panics
///
/// If the size range or the slice is empty.
pub fn fragments<'a>(parts: &'a [&'a str], size: impl Into<SizeRange>) -> Text<'a> {
    fragments_from(Cow::Borrowed(parts), size.into())
}

pub(super) fn fragments_from<'a>(parts: Cow<'a, [&'a str]>, size: SizeRange) -> Text<'a> {
    assert!(!parts.is_empty(), "fragments needs at least one part");
    Text {
        size,
        alphabet: Alphabet::Parts(parts),
    }
}

impl Strategy for Text<'_> {
    type Value = String;

    fn generate(&self, choices: &mut Choices) -> Result<String, Invalid> {
        let mut out = String::new();
        self.fill(choices, &mut out)?;
        Ok(out)
    }
}

impl Text<'_> {
    pub(super) fn fill(&self, choices: &mut Choices, out: &mut String) -> Result<(), Invalid> {
        out.clear();
        if let Alphabet::Parts(parts) = &self.alphabet {
            let sizer = Sizer::start(choices, self.size);
            let mut count = 0;
            while sizer.more(choices, count, false)? {
                let index = (0..parts.len()).generate(choices)?;
                out.push_str(parts[index]);
                count += 1;
            }
            return Ok(());
        }
        let bytes = (self.size.min()..=self.size.max()).generate(choices)?;
        if choices.is_random() {
            out.reserve(bytes.min(64 * 1024));
        }
        while out.len() < bytes {
            let ch = if matches!(self.alphabet, Alphabet::Ascii) {
                char::from((0_u8..=127).generate(choices)?)
            } else {
                scalar(choices, bytes - out.len())?
            };
            out.push(ch);
        }
        Ok(())
    }
}

fn scalar(choices: &mut Choices, remaining: usize) -> Result<char, Invalid> {
    const BOUNDARIES: &[char] = &[
        '\0',
        '\t',
        '\n',
        '\r',
        '\u{1f}',
        ' ',
        '\u{7f}',
        '\u{80}',
        '\u{7ff}',
        '\u{800}',
        '\u{d7ff}',
        '\u{e000}',
        '\u{ffff}',
        '\u{10000}',
        char::MAX,
    ];
    match choices.draw(3)? {
        0 | 1 => Ok(char::from((0_u8..=127).generate(choices)?)),
        2 => {
            let count = BOUNDARIES.partition_point(|ch| ch.len_utf8() <= remaining);
            Ok(BOUNDARIES[(0..count).generate(choices)?])
        }
        _ => {
            let max = match remaining {
                1 => 0x7f,
                2 => 0x7ff,
                3 => 0xffff - 0x800,
                _ => 0x10_ffff - 0x800,
            };
            let index = (0_u32..=max).generate(choices)?;
            Ok(super::arbitrary::scalar_at(index))
        }
    }
}
