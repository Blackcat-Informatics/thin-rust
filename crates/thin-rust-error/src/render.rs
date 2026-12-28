// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded display beside the original structured value.

use core::fmt::{self, Display, Write};

use crate::StructuredError;

/// A UTF-8 message and its original error. Visit `error` for all fields and
/// causes even when the message did not fit.
#[derive(Debug)]
pub struct Diagnostic<'buffer, 'error, E: ?Sized> {
    /// Longest complete UTF-8 prefix that fits.
    pub message: &'buffer str,
    /// Whether the display requested more storage.
    pub truncated: bool,
    /// The original error, including any structured causes.
    pub error: &'error E,
}

struct Buffer<'a> {
    bytes: &'a mut [u8],
    used: usize,
    truncated: bool,
}

impl Write for Buffer<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.truncated {
            return Err(fmt::Error);
        }
        let count = text.floor_char_boundary(self.bytes.len() - self.used);
        self.bytes[self.used..self.used + count].copy_from_slice(&text.as_bytes()[..count]);
        self.used += count;
        if count < text.len() {
            self.truncated = true;
            return Err(fmt::Error);
        }
        Ok(())
    }
}

/// Render one error in caller storage. A short buffer returns a truncated
/// diagnostic. Bytes after the message remain untouched. The writer does
/// not allocate. The cost of [`Display`] belongs to the producer.
///
/// # Errors
/// Return [`fmt::Error`] if the producer fails before the buffer fills.
/// A prefix may have been written.
///
/// # Panics
/// Propagates a panic from the producer.
pub fn render_into<'buffer, 'error, E: StructuredError + Display + ?Sized>(
    error: &'error E,
    bytes: &'buffer mut [u8],
) -> Result<Diagnostic<'buffer, 'error, E>, fmt::Error> {
    let mut output = Buffer {
        bytes,
        used: 0,
        truncated: false,
    };
    let result = write!(output, "{error}");
    if !output.truncated {
        result?;
    }
    let message =
        core::str::from_utf8(&output.bytes[..output.used]).map_err(|_invalid_utf8| fmt::Error)?;
    Ok(Diagnostic {
        message,
        truncated: output.truncated,
        error,
    })
}
