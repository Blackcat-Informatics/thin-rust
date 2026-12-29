// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Byte-exact snapshots. Only named file checks use the filesystem.
//! Compare resident values directly or write the actual bytes into a [Comparison].
use std::fmt;
use std::io::{self, Write};
use std::path::Path;
mod diff;
#[cfg(not(target_arch = "wasm32"))]
mod file;
#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
pub use file::{digest, valid_name};

/// JSON values and formatting options for [`crate::assert_json_snapshot!`].
pub use thin_rust_json as json;

/// The first unequal byte, or the shorter length for a prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Difference {
    /// Zero-based offset.
    pub offset: usize,
    /// Length of the entire reference.
    pub expected: usize,
    /// Length of the entire output.
    pub actual: usize,
}

/// Compare two complete byte strings without allocating.
///
/// # Errors
/// Returns the first difference and both lengths on disagreement.
pub fn compare(expected: &[u8], actual: &[u8]) -> Result<(), Difference> {
    if expected == actual {
        return Ok(());
    }
    Err(Difference {
        offset: expected
            .iter()
            .zip(actual)
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| expected.len().min(actual.len())),
        expected: expected.len(),
        actual: actual.len(),
    })
}

/// Compare streamed output against a borrowed fixture. Call [`Self::finish`]
/// after the last successful write to check for a mismatch or early EOF.
#[derive(Debug)]
#[must_use]
pub struct Comparison<'a> {
    expected: &'a [u8],
    offset: Option<usize>,
    actual: usize,
}
impl<'a> Comparison<'a> {
    /// Start a comparison at offset zero.
    pub const fn new(expected: &'a [u8]) -> Self {
        Self {
            expected,
            offset: None,
            actual: 0,
        }
    }
    /// Check the entire stream, including its length.
    ///
    /// # Errors
    /// Returns the first difference and both lengths on disagreement.
    pub fn finish(self) -> Result<(), Difference> {
        if self.offset.is_none() && self.expected.len() == self.actual {
            return Ok(());
        }
        Err(Difference {
            offset: self.offset.unwrap_or(self.actual),
            expected: self.expected.len(),
            actual: self.actual,
        })
    }
}
impl Write for Comparison<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let end = self
            .actual
            .checked_add(buf.len())
            .ok_or_else(|| io::Error::other("snapshot length overflow"))?;
        if self.offset.is_none() {
            let available = self
                .expected
                .get(self.actual..end.min(self.expected.len()))
                .unwrap_or_default();
            if let Err(d) = compare(available, buf) {
                self.offset = Some(self.actual + d.offset);
            }
        }
        self.actual = end;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl fmt::Write for Comparison<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.write_all(text.as_bytes()).map_err(|_error| fmt::Error)
    }
}

/// A named fixture or a resident reference supplied by the caller.
#[derive(Debug, Clone, Copy)]
pub enum Storage<'a> {
    /// Read a raw file under the package's tests/snapshots directory.
    File(&'a Path),
    /// A literal or embedded file, usable without host services.
    Resident(&'a [u8]),
}

/// Controls one comparison. Diagnostic limits never change equality.
#[derive(Debug, Clone, Copy)]
pub struct Settings<'a> {
    /// Stable identifier, relative to the snapshot directory.
    pub name: &'a str,
    /// Optional case identifier appended after an at sign.
    pub suffix: Option<&'a str>,
    /// Source of the approved bytes.
    pub storage: Storage<'a>,
    /// Maximum diagnostic bytes, at least 32.
    pub limit: usize,
    /// Lines of surrounding context on each side, capped at 32.
    pub context: usize,
    /// Use hexadecimal windows even for valid UTF-8.
    pub binary: bool,
}
impl<'a> Settings<'a> {
    /// Select an exact reference with an 8 KiB diagnostic and three context lines.
    #[must_use]
    pub const fn new(name: &'a str, storage: Storage<'a>) -> Self {
        Self {
            name,
            storage,
            suffix: None,
            limit: 8192,
            context: 3,
            binary: false,
        }
    }

    /// Compare a complete output with the selected fixture.
    ///
    /// # Errors
    /// Returns a disagreement, an invalid setting or a file operation failure.
    #[track_caller]
    pub fn check(&self, actual: &[u8]) -> Result<(), Error> {
        if self.limit < 32 {
            return Err(Error::Invalid("diagnostic limit below 32"));
        }
        match self.storage {
            Storage::Resident(expected) => {
                compare(expected, actual).map_err(|d| self.mismatch(expected, actual, d, 0))
            }
            #[cfg(not(target_arch = "wasm32"))]
            Storage::File(root) => file::check(self, root, actual),
            #[cfg(target_arch = "wasm32")]
            Storage::File(_) => Err(Error::Invalid("use a resident snapshot on WebAssembly")),
        }
    }

    /// Compare bytes and derive additional context from the full reference
    /// only after a mismatch within the supplied reference size limit.
    ///
    /// # Errors
    /// Returns the comparison error or a failure to reread the reference.
    #[track_caller]
    pub fn check_with_detail(
        &self,
        actual: &[u8],
        max_reference: usize,
        detail: impl FnOnce(&[u8]) -> String,
    ) -> Result<(), Error> {
        let (difference, mut diagnostic) = match self.check(actual) {
            Err(Error::Mismatch {
                difference,
                diagnostic,
            }) => (difference, diagnostic),
            other => return other,
        };
        if difference.expected <= max_reference {
            let explanation = match self.storage {
                Storage::Resident(bytes) => detail(bytes),
                #[cfg(not(target_arch = "wasm32"))]
                Storage::File(root) => {
                    use std::io::Read as _;
                    let path = file::path(self, root)?;
                    let mut bytes = vec![0; difference.expected];
                    std::fs::File::open(&path)
                        .and_then(|mut f| f.read_exact(&mut bytes))
                        .map_err(|e| Error::File(path, e))?;
                    detail(&bytes)
                }
                #[cfg(target_arch = "wasm32")]
                Storage::File(_) => {
                    return Err(Error::Invalid("use a resident snapshot on WebAssembly"));
                }
            };
            if !explanation.is_empty() {
                diagnostic = diff::annotate(&explanation, &diagnostic, self.limit);
            }
        }
        Err(Error::Mismatch {
            difference,
            diagnostic,
        })
    }

    fn mismatch(
        &self,
        expected: &[u8],
        actual: &[u8],
        difference: Difference,
        start: usize,
    ) -> Error {
        Error::Mismatch {
            difference,
            diagnostic: diff::render(self, expected, actual, difference, start),
        }
    }
}

/// Failure of a snapshot assertion.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// An invalid name, diagnostic budget or storage selection.
    Invalid(&'static str),
    /// A missing fixture, failed read or failed candidate capture.
    File(std::path::PathBuf, io::Error),
    /// The reference differs from the output.
    Mismatch {
        /// First difference in the complete values.
        difference: Difference,
        /// Bounded display for the failure.
        diagnostic: String,
    },
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
            Self::File(path, error) => write!(f, "snapshot {}: {error}", path.display()),
            Self::Mismatch { diagnostic, .. } => f.write_str(diagnostic),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File(_, e) => Some(e),
            _ => None,
        }
    }
}

/// Evaluate all comparisons before reporting their errors together.
///
/// # Panics
/// Panics with the collected diagnostics if any comparison fails.
#[track_caller]
pub fn group(checks: impl IntoIterator<Item = Result<(), Error>>) {
    use std::fmt::Write as _;
    let mut failures = String::new();
    for error in checks.into_iter().filter_map(Result::err) {
        let _ = writeln!(failures, "{error}");
    }
    assert!(failures.is_empty(), "{failures}");
}

/// Assert exact UTF-8 text against a named fixture. The embedded form takes
/// a borrowed reference such as an `include_str!` expansion.
///
/// # Panics
/// Panics on a difference or a failure to read the reference.
#[macro_export]
macro_rules! assert_snapshot {
    (embedded $expected:expr, $actual:expr $(,)?) => {{
        let actual = &$actual;
        let text: &str = ::core::convert::AsRef::as_ref(actual);
        let expected: &str = $expected;
        $crate::assert_snapshot_bytes!(@check ::core::stringify!($expected), text.as_bytes(), false,
            ::core::stringify!($actual), $crate::snapshot::Storage::Resident(expected.as_bytes()));
    }};
    ($name:expr, $actual:expr $(,)?) => {{
        let actual = &$actual;
        let text: &str = ::core::convert::AsRef::as_ref(actual);
        $crate::assert_snapshot_bytes!(@named $name, text.as_bytes(), false, ::core::stringify!($actual));
    }};
}

/// Assert a byte slice against a named binary fixture.
///
/// # Panics
/// Panics on a difference or file error.
#[macro_export]
macro_rules! assert_snapshot_bytes {
    (embedded $expected:expr, $actual:expr $(,)?) => {
        $crate::assert_snapshot_bytes!(@check ::core::stringify!($expected), $actual, true,
            ::core::stringify!($actual), $crate::snapshot::Storage::Resident($expected))
    };
    ($name:expr, $actual:expr $(,)?) => {
        $crate::assert_snapshot_bytes!(@named $name, $actual, true, ::core::stringify!($actual))
    };
    (@named $name:expr, $actual:expr, $binary:expr, $expression:expr) => {{
        let root = ::std::path::Path::new(::core::env!("CARGO_MANIFEST_DIR"));
        $crate::assert_snapshot_bytes!(@check $name, $actual, $binary, $expression,
            $crate::snapshot::Storage::File(root));
    }};
    (@check $name:expr, $actual:expr, $binary:expr, $expression:expr, $storage:expr) => {{
        let name: &str = $name;
        let mut settings = $crate::snapshot::Settings::new(name, $storage);
        settings.binary = $binary;
        if let Err(error) = settings.check(::core::convert::AsRef::as_ref(&$actual)) {
            ::core::panic!("{}: {}", $expression, error);
        }
    }};
}

/// Compare text with a literal or embedded string.
///
/// # Panics
/// Panics on a difference and suggests a replacement for small literals.
#[macro_export]
macro_rules! assert_inline_snapshot {
    ($actual:expr,@$expected:expr $(,)?) => {{
        let actual = &$actual;
        let text: &str = ::core::convert::AsRef::as_ref(actual);
        let expected: &str = $expected;
        let settings = $crate::snapshot::Settings::new(
            ::core::stringify!($actual),
            $crate::snapshot::Storage::Resident(expected.as_bytes()),
        );
        if let Err(error) = settings.check(text.as_bytes()) {
            if text.len() <= 512 {
                ::core::panic!("{}\nreplacement: @{:?}", error, text);
            }
            ::core::panic!("{}", error);
        }
    }};
}

/// Compare the pretty Debug representation against a named text fixture.
///
/// # Panics
/// Panics on a formatting, comparison or file error.
#[macro_export]
macro_rules! assert_debug_snapshot {
    ($name:expr,$actual:expr $(,)?) => {
        $crate::assert_snapshot!($name, ::std::format!("{:#?}", $actual))
    };
}

/// Compare formatted JSON with a raw fixture or an inline expectation.
/// The optional last argument is a [`json::Options`] value.
///
/// # Panics
/// Panics on invalid JSON, a resource limit, a file error or a difference.
#[macro_export]
macro_rules! assert_json_snapshot {
    (inline @$expected:expr, $value:expr $(, $options:expr)? $(,)?) => {
        $crate::assert_json_snapshot!(@check $crate::snapshot::Settings::new(
            ::core::stringify!($value), $crate::snapshot::Storage::Resident(($expected).as_bytes())
        ), $value $(, $options)?)
    };
    ($name:expr, $value:expr $(, $options:expr)? $(,)?) => {
        $crate::assert_json_snapshot!(@check $crate::snapshot::Settings::new(
            $name, $crate::snapshot::Storage::File(::std::path::Path::new(::core::env!("CARGO_MANIFEST_DIR")))
        ), $value $(, $options)?)
    };
    (@check $settings:expr, $value:expr) => {
        $crate::assert_json_snapshot!(@check $settings, $value, $crate::snapshot::json::Options::default())
    };
    (@check $settings:expr, $value:expr, $options:expr) => {{
        let options = $options;
        let text = match $crate::snapshot::json::format(&$value, options) {
            Ok(text) => text,
            Err(e) => ::core::panic!("{}: {}", ::core::stringify!($value), e),
        };
        let result = $settings.check_with_detail(text.as_bytes(), options.limits.output, |bytes| {
            let Ok(old) = ::core::str::from_utf8(bytes) else {
                return ::std::string::String::from("invalid UTF-8 in JSON fixture");
            };
            // Both sides already have their final wire spelling.
            let mut exact = $crate::snapshot::json::Options::exact();
            exact.limits = options.limits;
            exact.limits.input = options.limits.output;
            match $crate::snapshot::json::first_difference(old, &text, exact) {
                Ok(Some(path)) => ::std::format!("JSON pointer {path:?}"),
                Ok(None) => ::std::string::String::new(),
                Err(e) => ::std::format!("JSON comparison failed: {e}"),
            }
        });
        if let Err(error) = result {
            ::core::panic!("{}: {}", ::core::stringify!($value), error);
        }
    }};
}
