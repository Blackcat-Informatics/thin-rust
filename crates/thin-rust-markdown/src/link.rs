// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The parts of inline links.

use core::ops::Range;

use crate::blocks::definitions::{destination, skip_break, title};

/// Where the parts of a link are in a text.
#[derive(Clone, Debug)]
pub(crate) struct Parts {
    pub(crate) destination: Range<usize>,
    pub(crate) title: Option<Range<usize>>,
    pub(crate) end: usize,
}

/// Reads the destination and the title of an inline link, which begin with the `(`
/// at `at`.
pub(crate) fn inline(text: &str, at: usize) -> Option<Parts> {
    let bytes = text.as_bytes();
    let start = skip_break(text, at + 1);
    let mut parts = Parts {
        destination: start..start,
        title: None,
        end: start,
    };
    if bytes.get(start) != Some(&b')') {
        (parts.destination, parts.end) = destination(text, start)?;
        let next = skip_break(text, parts.end);
        if next > parts.end
            && let Some(found) = title(text, next)
        {
            parts.end = found.end + 1;
            parts.title = Some(found);
        }
        parts.end = skip_break(text, parts.end);
    }
    (bytes.get(parts.end) == Some(&b')')).then(|| {
        parts.end += 1;
        parts
    })
}
