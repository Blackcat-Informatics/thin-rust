// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The host of a test module on `wasm32-unknown-unknown`.
//!
//! The standard library has no command line, environment, console or clock on
//! that target. A test module takes them from thirteen functions of the
//! WebAssembly import module `thin_rust_testkit_host`, which the program that
//! runs the module supplies. A module that is run anywhere else does not start.
//!
//! # The calling convention
//!
//! * A pointer and a length are `u32` values: an address in the module's
//!   exported `memory` and a count of bytes. The host checks the range, copies
//!   what it reads before it returns, and keeps no pointer. It writes to no
//!   memory but the buffer of the call it answers.
//! * Text is UTF-8. The console functions pass the bytes on as they are.
//! * A function that returns text takes a buffer and its capacity. It returns
//!   the length of the whole text in bytes, or [`ABSENT`]. It writes the text
//!   if the whole of it fits and otherwise writes nothing, so the module can
//!   call again with a buffer of the returned length.
//! * The module accepts no more than [`MAX_TEXT`] bytes for one result, and for
//!   all arguments together with one byte more for each of them. Beyond that it
//!   writes a message to standard error and traps. It refuses a long result
//!   before it makes a buffer for it, and a count of arguments above the limit
//!   before it reads one. A sum above the limit is refused at the argument that
//!   passes it.
//! * A flag is 0 or 1. A time is a count of milliseconds as an `f64`.
//!
//! This is the one module of the crate with unsafe code, and it exists on this
//! target alone.

/// The length that says a text is absent. No text is this long.
const ABSENT: u32 = u32::MAX;

/// The most bytes that one result, or all arguments together, may have.
const MAX_TEXT: u32 = 1 << 20;

/// The capacity of the first buffer, which holds most results.
const FIRST_CAPACITY: usize = 256;

/// Where the failure message goes in an armed report.
pub(crate) const MESSAGE_SLOT: &str = "\u{0}thin-rust-testkit-message\u{0}";

/// Where the elapsed seconds, to two decimals, go in an armed report.
pub(crate) const ELAPSED_SLOT: &str = "\u{0}thin-rust-testkit-elapsed\u{0}";

/// An empty name cannot address an OS environment variable. A host that
/// answers this query with "sections-1" starts a fresh set of report rows.
/// Older hosts get complete reports on each arm.
pub(crate) fn start_sections() -> Option<Sections> {
    if env_var("").as_deref() == Some("sections-1") {
        Some(Sections)
    } else {
        None
    }
}

/// End a suite on any return, including an output error. Restore an outer
/// pending case if this suite ran inside one of its tests.
pub(crate) struct Sections;

impl Drop for Sections {
    fn drop(&mut self) {
        arm("", "\0end\0", 0.0);
    }
}

/// In sections-1, an arm starting with either tag records a completed
/// case. The failure tag is followed by its message, possibly empty.
/// All other arms set the pending case. The host fills the two slots on
/// abort in execution order for messages and UTF-8 order for names.
pub(crate) const PASS: &str = "\0pass\0";
pub(crate) const FAIL: &str = "\0fail\0";
pub(crate) const SUCCESSES: &str = "\0successes\0";
pub(crate) const FAILURES: &str = "\0failures\0";

mod import {
    // SAFETY: each declaration has the parameters and the result that the
    // convention above gives the host function of that name, and the host
    // supplies the functions under these names. A function that takes no
    // pointer has no condition on its call and is declared safe.
    #[link(wasm_import_module = "thin_rust_testkit_host")]
    unsafe extern "C" {
        #[link_name = "argCount"]
        pub(super) safe fn arg_count() -> u32;
        #[link_name = "arg"]
        pub(super) fn arg(index: u32, buffer: *mut u8, capacity: u32) -> u32;
        #[link_name = "envVar"]
        pub(super) fn env_var(
            name: *const u8,
            name_length: u32,
            buffer: *mut u8,
            capacity: u32,
        ) -> u32;
        #[link_name = "writeStdout"]
        pub(super) fn write_stdout(text: *const u8, length: u32);
        #[link_name = "writeStderr"]
        pub(super) fn write_stderr(text: *const u8, length: u32);
        #[link_name = "stdoutIsTerminal"]
        pub(super) safe fn stdout_is_terminal() -> u32;
        #[link_name = "nowMillis"]
        pub(super) safe fn now_millis() -> f64;
        #[link_name = "seal"]
        pub(super) safe fn seal();
        #[link_name = "unseal"]
        pub(super) safe fn unseal();
        #[link_name = "exit"]
        pub(super) safe fn exit(status: u32);
        #[link_name = "arm"]
        pub(super) fn arm(
            name: *const u8,
            name_length: u32,
            report: *const u8,
            report_length: u32,
            started_millis: f64,
        );
        #[link_name = "disarm"]
        pub(super) safe fn disarm();
        #[link_name = "fail"]
        pub(super) fn fail(message: *const u8, length: u32);
    }
}

/// The length of `bytes` as the convention passes it.
fn length_of(bytes: &[u8]) -> u32 {
    // A slice is no longer than isize::MAX, which is below 2^31 here.
    u32::try_from(bytes.len()).unwrap_or(ABSENT)
}

/// Say on the host's console why the host is not usable, and trap.
fn refuse(reason: &str) -> ! {
    write_stderr(format!("error: {reason}\n").as_bytes());
    panic!("{reason}");
}

/// The text that `fill` writes into the buffer it is given, or `None` where it
/// answers [`ABSENT`]. `what` names the text in a refusal.
fn receive(what: &str, mut fill: impl FnMut(&mut [u8]) -> u32) -> Option<String> {
    let mut buffer = [0; FIRST_CAPACITY];
    let length = fill(&mut buffer);
    if length == ABSENT {
        return None;
    }
    if length > MAX_TEXT {
        refuse(&format!(
            "the host gives {length} bytes for {what}, more than {MAX_TEXT}"
        ));
    }
    let bytes = if length <= length_of(&buffer) {
        buffer[..length as usize].to_vec()
    } else {
        let mut bytes = vec![0; length as usize];
        if fill(&mut bytes) != length {
            refuse(&format!("the host changed the length of {what}"));
        }
        bytes
    };
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(_) => refuse(&format!("the host gives no UTF-8 for {what}")),
    }
}

/// The command-line arguments after the module path.
pub(crate) fn args() -> Vec<String> {
    let count = import::arg_count();
    if count > MAX_TEXT {
        refuse(&format!(
            "the host counts {count} arguments, more than {MAX_TEXT}"
        ));
    }
    let mut args = Vec::with_capacity(count as usize);
    let mut total = 0;
    for index in 0..count {
        let text = receive("an argument", |buffer| {
            let capacity = length_of(buffer);
            // SAFETY: the pointer and the capacity are those of `buffer`, which
            // is borrowed for writing until the call returns.
            unsafe { import::arg(index, buffer.as_mut_ptr(), capacity) }
        });
        let Some(text) = text else {
            refuse("the host counts an argument that it does not give");
        };
        // One more for each argument, so that empty ones are bounded too.
        total += length_of(text.as_bytes()) + 1;
        if total > MAX_TEXT {
            refuse(&format!("the arguments have more than {MAX_TEXT} bytes"));
        }
        args.push(text);
    }
    args
}

/// The environment variable `name`, if it is set.
pub(crate) fn env_var(name: &str) -> Option<String> {
    receive(name, |buffer| {
        let capacity = length_of(buffer);
        let name_length = length_of(name.as_bytes());
        // SAFETY: the first pair is the pointer and the length of `name`, and
        // the second is that of `buffer`. Both are borrowed until the call
        // returns, `buffer` for writing.
        unsafe { import::env_var(name.as_ptr(), name_length, buffer.as_mut_ptr(), capacity) }
    })
}

/// Write `text` to standard output as it is.
pub(crate) fn write_stdout(text: &[u8]) {
    // SAFETY: the pointer and the length are those of `text`, which is borrowed
    // until the call returns.
    unsafe { import::write_stdout(text.as_ptr(), length_of(text)) }
}

/// Write `text` to standard error as it is.
pub(crate) fn write_stderr(text: &[u8]) {
    // SAFETY: the pointer and the length are those of `text`, which is borrowed
    // until the call returns.
    unsafe { import::write_stderr(text.as_ptr(), length_of(text)) }
}

/// Whether standard output is a terminal.
pub(crate) fn stdout_is_terminal() -> bool {
    import::stdout_is_terminal() != 0
}

/// Milliseconds on a monotonic clock that the seal never withdraws. It times
/// the run and is no source for a computation under test.
pub(crate) fn now_millis() -> f64 {
    import::now_millis()
}

/// Withdraw every host clock and entropy source until the matching [`unseal`].
/// Seals nest.
pub(crate) fn seal() {
    import::seal();
}

/// Undo one [`seal`].
pub(crate) fn unseal() {
    import::unseal();
}

/// Record the exit status of the run. The runner refuses a module that never
/// calls this.
pub(crate) fn exit(status: u8) {
    import::exit(u32::from(status));
}

/// Arm the report that is printed if the case `name` ends the module.
///
/// `report` is the rest of the console output of the run, with [`MESSAGE_SLOT`]
/// and [`ELAPSED_SLOT`] where the message and the elapsed seconds go.
/// `started_millis` is the start of the run on the clock of [`now_millis`].
pub(crate) fn arm(name: &str, report: &str, started_millis: f64) {
    let name_length = length_of(name.as_bytes());
    let report_length = length_of(report.as_bytes());
    // SAFETY: each pair is the pointer and the length of a string that is
    // borrowed until the call returns.
    unsafe {
        import::arm(
            name.as_ptr(),
            name_length,
            report.as_ptr(),
            report_length,
            started_millis,
        );
    }
}

/// The armed case ended. Its report is dropped.
pub(crate) fn disarm() {
    import::disarm();
}

/// The armed case failed with `message`: print its report. The module traps
/// next.
pub(crate) fn fail(message: &str) {
    // SAFETY: the pointer and the length are those of `message`, which is
    // borrowed until the call returns.
    unsafe { import::fail(message.as_ptr(), length_of(message.as_bytes())) }
}

/// Reads of one host clock and one entropy source, for the fixture that proves
/// the seal. They come from the import module `thin_rust_testkit_probe`, and a
/// module that does not call them does not import it.
#[doc(hidden)]
pub mod probe {
    mod import {
        // SAFETY: the host supplies both functions under these names. They
        // take nothing and return a number, so no call has a condition.
        #[link(wasm_import_module = "thin_rust_testkit_probe")]
        unsafe extern "C" {
            #[link_name = "dateNow"]
            pub(super) safe fn date_now() -> f64;
            #[link_name = "mathRandom"]
            pub(super) safe fn math_random() -> f64;
        }
    }

    /// `Date.now()` as the module sees it.
    #[must_use]
    pub fn date_now() -> f64 {
        import::date_now()
    }

    /// `Math.random()` as the module sees it.
    #[must_use]
    pub fn math_random() -> f64 {
        import::math_random()
    }
}
