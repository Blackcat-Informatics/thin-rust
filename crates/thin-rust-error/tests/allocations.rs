// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What each public path allocates, and the size of the values it hands out.

#![forbid(unsafe_code)]

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError, visit_list};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Counts events and keeps nothing.
#[derive(Default)]
struct Tally {
    events: u32,
}

impl<'error> ErrorVisitor<'error> for Tally {
    fn variant(&mut self, _: &'static str) {
        self.events += 1;
    }

    fn value(&mut self, _: Option<&'static str>, value: ErrorValue<'error>) {
        self.events += 1;
        if let ErrorValue::Cause(nested) | ErrorValue::Record(nested) = value {
            nested.visit(self);
        }
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {
        self.events += 1;
    }

    fn end_list(&mut self) {
        self.events += 1;
    }

    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {
        self.events += 1;
    }

    fn end_record(&mut self) {
        self.events += 1;
    }
}

/// The allocations made while `work` runs on this thread.
fn allocations<T>(work: impl FnOnce() -> T) -> (T, u64) {
    let window = CurrentThreadWindow::open();
    let result = work();
    (result, window.close().allocations)
}

#[derive(Debug, PartialEq, Eq)]
enum Layer {
    Number(core::num::ParseIntError),
    Text(core::str::Utf8Error),
}

thin_rust_error::variant_from!(Layer {
    Number(core::num::ParseIntError),
    Text(core::str::Utf8Error),
});

impl StructuredError for Layer {
    thin_rust_error::error_visit! {
        Number(cause) => "layer-number" { "cause" => Cause(cause) },
        Text(cause) => "layer-text" { "cause" => Cause(cause) },
    }
}

impl core::fmt::Display for Layer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("a lower layer refused the input")
    }
}

thin_rust_error::error_sources!(Layer, Number, Text);

fn number(text: &str) -> Result<u8, Layer> {
    Ok(text.parse::<u8>()?)
}

#[test]
fn making_converting_and_visiting_an_error_allocates_nothing() {
    let (made, count) = allocations(|| number("x"));
    assert_eq!(count, 0);
    let Err(error) = made else {
        panic!("the text is not a number");
    };
    let mut tally = Tally::default();
    let ((), count) = allocations(|| {
        error.visit(&mut tally);
        let _ = core::error::Error::source(&error);
    });
    assert_eq!(count, 0);
    // The layer code, its cause, the parse code, its kind, then the kind's
    // code and two fields.
    assert_eq!(tally.events, 7);
}

#[test]
fn the_values_of_core_and_a_borrowed_list_allocate_nothing() {
    let invalid = core::hint::black_box([0x61_u8, 0xff]);
    let Err(utf8) = core::str::from_utf8(&invalid) else {
        panic!("the bytes are not UTF-8");
    };
    let entries = [1_u32, 2, 3];
    let mut tally = Tally::default();
    let ((), count) = allocations(|| {
        utf8.visit(&mut tally);
        ().visit(&mut tally);
        7_usize.visit(&mut tally);
        "text".visit(&mut tally);
        (1_u32, 2_u32).visit(&mut tally);
        visit_list(
            &mut tally,
            Some("entries"),
            entries
                .iter()
                .map(|entry| ErrorValue::Unsigned(u128::from(*entry))),
        );
    });
    assert_eq!(count, 0);
}

#[test]
fn a_field_value_stays_within_32_bytes() {
    // The widest payload is a 128-bit integer; a borrow is two pointers.
    assert!(size_of::<ErrorValue<'_>>() <= 32);
    assert_eq!(size_of::<&dyn StructuredError>(), 2 * size_of::<usize>());
}

#[cfg(feature = "std")]
mod standard {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

    use thin_rust_error::{IoFailure, StructuredError, io_error};

    use super::{Tally, allocations, number};

    /// A cause whose rendering reports a failure after its first word.
    #[derive(Debug)]
    struct Mute;

    impl core::fmt::Display for Mute {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.write_str("partial")?;
            Err(core::fmt::Error)
        }
    }

    impl core::error::Error for Mute {}

    #[test]
    fn an_opaque_capture_keeps_its_message_and_never_panics() {
        // The shared payload and the message text.
        let simple = std::io::Error::from(std::io::ErrorKind::NotFound);
        let (failure, count) = allocations(|| IoFailure::from(simple));
        assert_eq!(count, 2);
        let hasher = BuildHasherDefault::<DefaultHasher>::default();
        let (same, count) = allocations(|| {
            let twin = failure.clone();
            failure == twin && hasher.hash_one(&failure) == hasher.hash_one(&twin)
        });
        assert_eq!(count, 0);
        assert!(same);

        let broken = IoFailure::from(std::io::Error::other(Mute));
        assert_eq!(broken.message(), "partial");
        assert_eq!(broken.to_string(), "partial");
    }

    #[test]
    fn the_values_of_the_standard_library_allocate_nothing() {
        let reserve = std::vec::Vec::<u8>::new().try_reserve_exact(usize::MAX);
        let earlier = std::time::UNIX_EPOCH
            .duration_since(std::time::UNIX_EPOCH + core::time::Duration::from_secs(1));
        let (Err(reserve), Err(earlier)) = (reserve, earlier) else {
            panic!("both requests are refused");
        };
        let text = std::string::String::from("owned");
        let mut tally = Tally::default();
        let ((), count) = allocations(|| {
            reserve.visit(&mut tally);
            earlier.visit(&mut tally);
            text.visit(&mut tally);
        });
        assert_eq!(count, 0);
        // One code; one code and two fields; one code and one field.
        assert_eq!(tally.events, 6);
    }

    #[test]
    fn an_io_failure_is_one_pointer_and_shares_its_capture() {
        assert_eq!(size_of::<Result<(), IoFailure>>(), size_of::<usize>());
        let failure = IoFailure::from(std::io::Error::from(std::io::ErrorKind::NotFound));
        let mut tally = Tally::default();
        let (copies, count) = allocations(|| {
            failure.visit(&mut tally);
            failure.original().visit(&mut tally);
            let _ = failure.message().len();
            (failure.clone(), failure.clone())
        });
        assert_eq!(count, 0);
        assert_eq!(copies.0, copies.1);
    }

    #[test]
    fn a_typed_cause_crosses_the_io_channel_without_rendering() {
        let Err(cause) = number("x") else {
            panic!("the text is not a number");
        };
        // One box for the cause behind its erased type, and the two that
        // `std::io::Error::new` makes for a custom payload.
        let (carried, count) = allocations(|| io_error(std::io::ErrorKind::InvalidData, cause));
        assert_eq!(count, 3);
        // The capture is one shared payload. No message is rendered.
        let (failure, count) = allocations(|| IoFailure::from(carried));
        assert_eq!(count, 1);
        let mut tally = Tally::default();
        let ((), count) = allocations(|| failure.visit(&mut tally));
        assert_eq!(count, 0);
        // Presentation is rendered on the first request and kept.
        let (first, rendering) = allocations(|| failure.message().len());
        let (second, count) = allocations(|| failure.message().len());
        assert!(rendering > 0);
        assert_eq!(count, 0);
        assert_eq!(first, second);
        assert!(failure.native_cause().is_some());
    }
}

#[test]
fn diagnostic_preserves_utf8_and_reports_producer_failure() -> core::fmt::Result {
    enum Sample {
        Text,
        Fail,
    }
    impl StructuredError for Sample {
        thin_rust_error::error_visit! {
            Text => "sample.text" {},
            Fail => "sample.fail" {},
        }
    }
    impl core::fmt::Display for Sample {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            match self {
                Self::Text => f.write_str("aβ"),
                Self::Fail => Err(core::fmt::Error),
            }
        }
    }
    let mut bytes = [0; 3];
    let (result, count) = allocations(|| thin_rust_error::render_into(&Sample::Text, &mut bytes));
    let diagnostic = result?;
    assert_eq!(count, 0);
    assert_eq!((diagnostic.message, diagnostic.truncated), ("aβ", false));
    bytes.fill(42);
    let short = thin_rust_error::render_into(&Sample::Text, &mut bytes[..2])?;
    assert_eq!((short.message, short.truncated), ("a", true));
    assert_eq!(bytes, [b'a', 42, 42]);
    let empty = thin_rust_error::render_into(&Sample::Text, &mut [])?;
    assert_eq!((empty.message, empty.truncated), ("", true));
    assert!(thin_rust_error::render_into(&Sample::Fail, &mut bytes).is_err());
    Ok(())
}
