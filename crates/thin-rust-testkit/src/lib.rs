// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Test support that a crate takes as a development dependency.
//!
//! | Need | Item |
//! |---|---|
//! | compare output with a file in the repository, byte for byte | [`golden`], [`assert_golden!`] |
//! | a scratch directory or file that removes itself | `TempDir`, `NamedTempFile`, `temp_dir!`, `temp_file!` |
//! | record answers once and replay them against another implementation | [`vectors`] |
//! | the same pseudo-random data on every run and every target | [`rng`] |
//! | the correct rounding of a numeric conversion | [`exact`] |
//! | check where a scanner stops, over all Unicode scalars | [`scalars`] |
//! | check a property over generated input and shrink a failure | [`prop`], [`prop_test!`] |
//! | compare a streaming reader with a complete input | [`check_splits`] |
//! | run a test target of plain functions, natively and in Node.js | [`harness`], [`harness_main!`] |
//! | measure a routine and compare it with a saved run | [`mod@bench`], [`bench_group!`], [`bench_main!`] |
//! | read the fields of a structured error without rendering it | [`error_capture`] |
//! | the workspace root, and the Rust sources below a directory | [`paths`], [`workspace_root!`] |
//! | nested input, filler text, a hexadecimal dump | [`text`] |
//!
//! The scratch types and their macros do not exist on
//! `wasm32-unknown-unknown`, which has no file system.
//!
//! ```
//! use thin_rust_testkit::{exact::Rational, rng::SplitMix64, vectors};
//!
//! let mut stream = SplitMix64::new(0);
//! assert_eq!(stream.next_u64(), 0xe220_a839_7b1d_cdaf);
//! assert_eq!(Rational::parse("0.1").map(|tenth| tenth.to_f64()), Some(0.1));
//! assert_eq!(vectors::encode_str("a b"), "a\\x20b");
//! ```
//!
//! # A failure is a panic
//!
//! A test fails by a panic. An item that checks something, or that prepares
//! what a test cannot go on without, therefore panics with the reason, and its
//! documentation says when. An item that returns a `Result` leaves the choice
//! to the caller.
//!
//! This crate is a development tool. A shipped crate names it under
//! `[dev-dependencies]` alone. It depends on thin-rust crates and the standard
//! library, and on nothing else.

// The imports of the WebAssembly host are unsafe code. `host` is the one module
// that holds it, and only on that target.
#![cfg_attr(not(target_arch = "wasm32"), forbid(unsafe_code))]
#![cfg_attr(target_arch = "wasm32", deny(unsafe_code))]
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails by a panic, and each public item documents its own"
)]

pub mod bench;
pub mod error_capture;
pub mod exact;
pub mod golden;
pub mod harness;
#[cfg(target_arch = "wasm32")]
#[expect(
    unsafe_code,
    reason = "declares and calls the imports of the WebAssembly host"
)]
mod host;
pub mod paths;
pub mod prop;
pub mod rng;
pub mod scalars;
pub mod snapshot;
#[cfg(not(target_arch = "wasm32"))]
mod temp;
pub mod text;
pub mod vectors;

#[cfg(not(target_arch = "wasm32"))]
pub use temp::{NamedTempFile, TempDir};

#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub use host::probe;

/// The calling crate's workspace root, or its standalone package root.
///
/// Captures `CARGO_MANIFEST_DIR` where this macro is expanded and delegates
/// ancestor discovery to [`paths::workspace_root_from`]. No Cargo process runs.
///
/// # Panics
/// When no ancestor manifest declares a `[workspace]` or `[package]` table.
#[macro_export]
macro_rules! workspace_root {
    () => {
        $crate::paths::workspace_root_from(::std::path::Path::new(::core::env!(
            "CARGO_MANIFEST_DIR"
        )))
        .expect("the calling crate has no ancestor Cargo workspace or package manifest")
    };
}

/// Write a `harness = false` target's `main` over plain functions.
///
/// `harness_main!(case_a, case_b)` expands to a `fn main() -> ExitCode` that
/// hands one [`harness::Trial`] per function to [`harness::main`], in the
/// order written. Each case is named by its function's identifier. It passes
/// when the function returns, and fails when it panics. Attributes written
/// before an identifier apply to that case's registration, so
/// `#[cfg(not(target_arch = "wasm32"))] native_only_case` registers the case
/// only where the function exists.
/// `harness_main!(serial; case_a, case_b)` uses [`harness::serial_main`]
/// to isolate whole-process measurements from concurrent runner traffic.
///
/// ```no_run
/// fn arithmetic() {
///     assert_eq!(1 + 1, 2);
/// }
///
/// #[cfg(not(target_arch = "wasm32"))]
/// fn native_only() {}
///
/// thin_rust_testkit::harness_main!(
///     arithmetic,
///     #[cfg(not(target_arch = "wasm32"))]
///     native_only,
/// );
/// ```
#[macro_export]
macro_rules! harness_main {
    ($( $(#[$meta:meta])* $case:ident ),+ $(,)?) => {
        $crate::harness_main!(@entry main; $( $(#[$meta])* $case ),+);
    };
    (serial; $( $(#[$meta:meta])* $case:ident ),+ $(,)?) => {
        $crate::harness_main!(@entry serial_main; $( $(#[$meta])* $case ),+);
    };
    (@entry $entry:ident; $( $(#[$meta:meta])* $case:ident ),+ $(,)?) => {
        fn main() -> ::std::process::ExitCode {
            // `mut` is unused when every registration is configured away.
            #[allow(unused_mut, clippy::vec_init_then_push)]
            let mut trials: ::std::vec::Vec<$crate::harness::Trial> = ::std::vec::Vec::new();
            $(
                $(#[$meta])*
                trials.push($crate::harness::Trial::static_test(
                    ::core::stringify!($case),
                    || {
                        $case();
                        ::core::result::Result::Ok(())
                    },
                ));
            )+
            $crate::harness::$entry(trials)
        }
    };
}

/// A fresh [`TempDir`] under the calling test's `CARGO_TARGET_TMPDIR`.
///
/// `temp_dir!()` uses the default name prefix; `temp_dir!("prefix-")` names
/// the directory `prefix-<pid>-<counter>-<nanos>`. The variable is read with
/// `env!` where the macro is *expanded*, so it resolves in the integration test
/// or bench that calls it. Cargo
/// sets it for exactly those targets, and the macro is a compile error anywhere
/// else. Evaluates to `std::io::Result<TempDir>`, with the errors of
/// [`TempDir::with_prefix_in`].
#[cfg(not(target_arch = "wasm32"))]
#[macro_export]
macro_rules! temp_dir {
    () => {
        $crate::TempDir::new_in(::core::env!("CARGO_TARGET_TMPDIR"))
    };
    ($prefix:expr $(,)?) => {
        $crate::TempDir::with_prefix_in($prefix, ::core::env!("CARGO_TARGET_TMPDIR"))
    };
}

/// A fresh [`NamedTempFile`] under the calling test's `CARGO_TARGET_TMPDIR`.
///
/// The file counterpart of [`temp_dir!`], with the same prefix form and the
/// same call-site resolution. Evaluates to `std::io::Result<NamedTempFile>`.
#[cfg(not(target_arch = "wasm32"))]
#[macro_export]
macro_rules! temp_file {
    () => {
        $crate::NamedTempFile::new_in(::core::env!("CARGO_TARGET_TMPDIR"))
    };
    ($prefix:expr $(,)?) => {
        $crate::NamedTempFile::with_prefix_in($prefix, ::core::env!("CARGO_TARGET_TMPDIR"))
    };
}

/// Compare `actual` against the calling crate's `tests/golden/<name>`, or
/// rewrite that file when `THIN_RUST_REGENERATE_GOLDEN=1`.
///
/// `CARGO_MANIFEST_DIR` is read where the macro is expanded, so the golden
/// directory is the calling crate's. See [`golden`] for the comparison rules.
///
/// # Panics
///
/// When the text differs from the file, or the file cannot be read or written.
#[macro_export]
macro_rules! assert_golden {
    ($name:expr, $actual:expr $(,)?) => {
        $crate::golden::assert_golden_in(
            ::std::path::Path::new(::core::env!("CARGO_MANIFEST_DIR")),
            $name,
            $actual,
        )
    };
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

/// Compare every two-part division of a small fixture with a complete
/// result. Use a `Result` to check refusals and absolute offsets as well.
/// The callback starts a fresh stream for each pair, including empty parts.
///
/// # Panics
/// Panics at the first difference with the byte offset of the split, or
/// if `read` panics. Use the same fixture on native and WebAssembly hosts.
pub fn check_splits<T: PartialEq + std::fmt::Debug>(
    input: &[u8],
    expected: &T,
    read: impl FnMut(&[u8], &[u8]) -> T,
) {
    check_splits_at(input, 0..=input.len(), expected, read);
}

/// Check selected two-part divisions against one expected result. Each
/// offset starts a fresh stream, including at zero and the end of input.
///
/// # Panics
/// If no offsets are supplied, an offset is out of bounds, `read` panics,
/// or the result differs at any selected offset.
pub fn check_splits_at<T: PartialEq + std::fmt::Debug>(
    input: &[u8],
    offsets: impl IntoIterator<Item = usize>,
    expected: &T,
    mut read: impl FnMut(&[u8], &[u8]) -> T,
) {
    let mut checked = false;
    for at in offsets {
        let (first, second) = input.split_at(at);
        assert_eq!(&read(first, second), expected, "split at byte {at}");
        checked = true;
    }
    assert!(checked, "no split offsets supplied");
}

/// Check one stream split at nondecreasing byte offsets. Repeated offsets
/// yield empty chunks. The last chunk always extends to the end, so the
/// empty plan gives a single chunk. No chunk storage is allocated.
///
/// # Panics
/// If an offset decreases or exceeds the input length, `read` panics,
/// or the result differs. The whole plan is validated before reading,
/// even for a reader that rejects a prefix.
pub fn check_chunks<'a, T: PartialEq + std::fmt::Debug>(
    input: &'a [u8],
    offsets: &[usize],
    expected: &T,
    read: impl FnOnce(&mut dyn Iterator<Item = &'a [u8]>) -> T,
) {
    assert!(
        offsets.is_sorted() && offsets.last().is_none_or(|&end| end <= input.len()),
        "invalid chunk offsets {offsets:?} for {} bytes",
        input.len()
    );
    let mut start = 0;
    let mut chunks = offsets.iter().copied().chain([input.len()]).map(|end| {
        let chunk = &input[start..end];
        start = end;
        chunk
    });
    assert_eq!(&read(&mut chunks), expected, "chunk offsets {offsets:?}");
}
