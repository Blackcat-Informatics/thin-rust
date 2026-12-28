// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What a caller keeps after a refusal: the live total covers exactly the buffers
//! that still exist, and no data of the caller is lost.

#![forbid(unsafe_code)]

use std::collections::BinaryHeap;
use std::error::Error;
use std::fmt;

use thin_rust_allocation::{
    Admission, CapacityError, Ceiling, Memory, OrderedTable, OwnedText, SharedText, SortedError,
    StorageError,
};

const REFUSED: StorageError = StorageError::AdmissionFailed;

/// An account that refuses a chosen step, or every smaller total.
#[derive(Default)]
struct Strict {
    live: usize,
    steps: Option<u32>,
    keeps: bool,
}

impl Admission for Strict {
    fn progress_enabled(&self) -> bool {
        self.steps.is_some()
    }
    fn checkpoint(&mut self, _: u64) -> Result<(), StorageError> {
        if let Some(steps) = &mut self.steps {
            *steps = steps.checked_sub(1).ok_or(REFUSED)?;
        }
        Ok(())
    }
    fn resize(&mut self, live: usize) -> Result<(), StorageError> {
        if self.keeps && live < self.live {
            return Err(REFUSED);
        }
        self.live = live;
        Ok(())
    }
}

#[test]
fn a_refused_append_refunds_the_source_and_keeps_what_moved() {
    let mut account = Ceiling(100);
    let mut memory = Memory::new(&mut account);
    let mut destination = memory.collect([1_u64]).unwrap();
    let source = memory.collect([2_u64, 3, 4, 5]).unwrap();
    assert_eq!(memory.append(&mut destination, source), Err(REFUSED));
    assert_eq!(
        memory.admitted_bytes(),
        destination.capacity() * size_of::<u64>()
    );
    assert!(destination.starts_with(&[1]) && [1, 2, 3, 4, 5].starts_with(&destination));
    memory.release_vec(destination).unwrap();
    assert_eq!(memory.admitted_bytes(), 0);
}

#[test]
fn a_refused_refund_keeps_every_entry_of_a_heap() {
    let mut account = Strict::default();
    let mut memory = Memory::new(&mut account);
    let mut heap = BinaryHeap::new();
    for value in 0..4_u64 {
        memory.push_heap(&mut heap, value).unwrap();
    }
    memory.admission_mut().keeps = true;
    assert_eq!(memory.push_heap(&mut heap, 4), Err(REFUSED));
    assert_eq!(heap.into_sorted_vec(), [0, 1, 2, 3]);
}

#[test]
fn a_refused_sort_refunds_its_index_and_keeps_the_order() {
    let words = 2 * size_of::<usize>();
    let mut account = Ceiling(words + words / 2);
    let mut memory = Memory::new(&mut account);
    let mut values = [2, 1];
    assert_eq!(memory.sort_by(&mut values, Ord::cmp), Err(REFUSED));
    assert_eq!((values, memory.admitted_bytes()), ([2, 1], 0));
}

/// Writes, and answers as told: with the result of the sink, or with its own.
struct Writes(&'static str, Option<fmt::Result>);
impl fmt::Display for Writes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("text")?;
        let written = f.write_str(self.0);
        self.1.unwrap_or(written)
    }
}

#[test]
fn a_failed_format_refunds_its_text_and_reports_the_refusal() {
    let long = "a suffix over the limit";
    let mut account = Ceiling(16);
    let mut memory = Memory::new(&mut account);
    for (value, cause) in [
        (Writes(long, None), REFUSED),
        (Writes(long, Some(Ok(()))), REFUSED),
        (
            Writes("", Some(Err(fmt::Error))),
            StorageError::FormattingFailed,
        ),
    ] {
        assert_eq!(memory.format(&value), Err(cause));
        assert_eq!(memory.format_with_progress(&value), Err(cause));
        assert_eq!(memory.admitted_bytes(), 0);
    }
}

#[test]
fn a_refused_step_keeps_the_original_text() {
    let mut account = Strict {
        steps: Some(3),
        ..Strict::default()
    };
    let mut memory = Memory::new(&mut account);
    let mut text = memory.string("original").unwrap();
    memory.admission_mut().steps = Some(2);
    let suffix = "x".repeat(300);
    assert_eq!(memory.push_str(&mut text, &suffix), Err(REFUSED));
    assert_eq!(text, "original");
    assert_eq!(memory.admitted_bytes(), text.capacity());
}

#[test]
fn a_named_refusal_is_the_source_of_a_storage_error() {
    let full = CapacityError::new("rows", 2, 1);
    let error = StorageError::from(full);
    assert_eq!(error.source().unwrap().downcast_ref(), Some(&full));
    assert!(REFUSED.source().is_none());
}

#[test]
fn a_panic_in_a_destructor_leaves_an_empty_table() {
    struct Fails;
    impl Drop for Fails {
        fn drop(&mut self) {
            assert!(std::thread::panicking(), "injected destructor panic");
        }
    }
    let mut account = Ceiling(usize::MAX);
    let mut memory = Memory::new(&mut account);
    let mut table = OrderedTable::default();
    for key in 0..3 {
        table.insert(key, Some(Fails), &mut memory).unwrap();
    }
    let cleared = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| table.clear()));
    assert!(cleared.is_err());
    assert_eq!((table.len(), table.get(&1).is_some()), (0, false));
    table.insert(1, None, &mut memory).unwrap();
    assert_eq!(table.len(), 1);
}

#[test]
fn a_text_honors_the_width_and_the_precision_of_a_format() {
    assert_eq!(format!("{:>6.3}", OwnedText::from("words")), "   wor");
    assert_eq!(format!("{:<5}|", SharedText::from_static("abc")), "abc  |");
}

#[test]
fn a_refused_sorted_load_refunds_only_its_own_slots() {
    let mut account = Strict::default();
    let mut memory = Memory::new(&mut account);
    memory.add_bytes(5).unwrap();
    for last in [0, 2] {
        let rejected = OrderedTable::from_sorted([(1, ()), (2, ()), (last, ())], &mut memory);
        assert_eq!(rejected.unwrap_err(), SortedError::OutOfOrder { index: 2 });
        assert_eq!(memory.admitted_bytes(), 5);
    }
    // Stop during input, then after the last pair while linking the tree.
    for steps in [1, 4] {
        memory.admission_mut().steps = Some(steps);
        let rejected = OrderedTable::from_sorted((0..3).map(|key| (key, ())), &mut memory);
        assert_eq!(rejected.unwrap_err(), SortedError::Storage(REFUSED));
        assert_eq!(memory.admitted_bytes(), 5);
        assert_eq!(memory.admission().live, 5);
    }
    memory.admission_mut().steps = None;
    memory.admission_mut().keeps = true;
    let rejected = OrderedTable::from_sorted([(1, ()), (1, ())], &mut memory);
    assert_eq!(rejected.unwrap_err(), SortedError::OutOfOrder { index: 1 });
    assert!(memory.admitted_bytes() > 5);
    assert_eq!(memory.admitted_bytes(), memory.admission().live);
}
