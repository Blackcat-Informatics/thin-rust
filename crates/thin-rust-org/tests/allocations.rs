// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The memory that the reader holds follows the lines and events, not the bytes
//! of a name.

#![forbid(unsafe_code)]

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_org::{Limits, parse};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn a_long_block_name_takes_one_record() {
    let source = "#+begin_a\n#+end_".to_owned() + &"x".repeat(1 << 16);
    let limits = Limits {
        length: source.len(),
        occurrences: 2,
        level: 1,
        task_words: 1,
        task_word_length: 4,
    };
    let window = CurrentThreadWindow::open();
    let events = parse(&source, &["TODO"], limits);
    let measured = window.close();
    assert_eq!(events.map(|events| events.len()), Ok(2));
    assert!(measured.peak_working_bytes <= 1024, "{measured:?}");
}
