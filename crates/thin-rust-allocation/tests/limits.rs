// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The exact limits of every charged operation, the progress step and the
//! published identity of each refusal.

#![forbid(unsafe_code)]
#![expect(clippy::unwrap_used, clippy::panic, reason = "a case fails by a panic")]

use std::collections::BinaryHeap;
use std::fmt::Write as _;
use std::marker::PhantomPinned;
use std::panic::{RefUnwindSafe, UnwindSafe};

use thin_rust_allocation::{
    Admission, CapacityError, Ceiling, Memory, OrderedTable, Resident, Shared, SharedAllocError,
    SharedBuffer, SharedBufferMut, SharedCloneError, SharedOwned, SharedText, SharedView,
    SortedError, StorageError, bounded_growth_capacity, growth_capacity,
};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

const WORD: usize = size_of::<usize>();

type Operation = fn(&mut Memory<'_, Ceiling>) -> Result<(), StorageError>;

/// Each operation passes at the ceiling of its greatest live total, which counts
/// an old buffer beside its replacement, and is refused one byte below it.
#[test]
fn an_operation_is_admitted_at_its_exact_limit_and_refused_below_it() {
    let shared = SharedBuffer::<u64>::required_bytes(2, 3).unwrap();
    #[cfg(target_pointer_width = "64")]
    assert_eq!(shared, 2 * 16 + 3 * 8 + 2 * (16 + 24));
    let operations: [(&str, usize, Operation); 13] = [
        ("string", 3, |m| m.string("abc").map(drop)),
        ("format", 8, |m| m.format(&1234).map(drop)),
        ("reserve", 16, |m| m.reserve(&mut Vec::<u32>::new(), 4)),
        ("grow", 48, |m| {
            let mut values = m.collect([1_u32, 2, 3, 4])?;
            m.push(&mut values, 5)
        }),
        ("push_heap", 32, |m| {
            m.push_heap(&mut BinaryHeap::new(), 1_u64)
        }),
        ("sort_by", 12 + 6 * WORD, |m| {
            let mut values = m.collect([2_u32, 1, 3])?;
            m.sort_by(&mut values, Ord::cmp)
        }),
        ("boxed", 8, |m| m.boxed(1_u64).map(drop)),
        ("boxed_slice", 28, |m| {
            let mut values = Vec::new();
            m.reserve(&mut values, 4)?;
            values.extend([1_u32, 2, 3]);
            m.boxed_slice(values).map(drop)
        }),
        ("shared_buffers", shared, |m| {
            SharedBuffer::new_array_with_memory(2, 3, 0_u64, m).map(drop)
        }),
        ("shared", 2 * WORD, |m| {
            m.add_bytes(Shared::<usize>::allocation_layout().size())
        }),
        ("shared_owned", 3 * WORD, |m| {
            m.add_bytes(SharedOwned::<usize>::allocation_layout::<usize>().size())
        }),
        ("extend", 48, |m| {
            m.extend(&mut Vec::new(), [1_u32, 2, 3, 4, 5])
        }),
        ("append_text", 8, |m| {
            m.append_text(&mut String::new(), |out| out.push_str("abc"))
        }),
    ];
    for (name, bytes, operation) in operations {
        let mut exact = Ceiling(bytes);
        assert_eq!(operation(&mut Memory::new(&mut exact)), Ok(()), "{name}");
        let mut below = Ceiling(bytes - 1);
        assert_eq!(
            operation(&mut Memory::new(&mut below)),
            Err(StorageError::AdmissionFailed),
            "{name}"
        );
    }
}

/// A caller that charges an array of handles is refused at the same limit on every
/// path, so each handle has one width, and an empty place in an array costs no more.
#[test]
fn a_handle_has_the_same_width_on_every_path() {
    fn widths<T>() -> (usize, usize) {
        (size_of::<T>() / WORD, size_of::<Option<T>>() / WORD)
    }
    assert_eq!(widths::<Shared<u64>>(), (1, 1));
    assert_eq!(widths::<SharedView<u64, u8>>(), (3, 3));
    assert_eq!(widths::<SharedOwned<u64>>(), (2, 2));
    assert_eq!(widths::<SharedText>(), (3, 3));
    assert_eq!(widths::<SharedBuffer<u8>>(), (2, 2));
    assert_eq!(widths::<SharedBufferMut<'_, u8>>(), (3, 3));
}

/// Each handle has the same automatic traits on every path.
#[test]
fn a_handle_crosses_threads_and_unwinding_where_its_value_may() {
    fn free<T: Send + Sync + Unpin + UnwindSafe + RefUnwindSafe>() {}
    fn moves<T: Unpin>() {}
    free::<Shared<u64>>();
    free::<SharedView<u64, u8>>();
    free::<SharedOwned<u64>>();
    free::<SharedText>();
    free::<SharedBuffer<u8>>();
    moves::<Shared<PhantomPinned>>();
    moves::<SharedView<PhantomPinned, PhantomPinned>>();
    moves::<SharedOwned<PhantomPinned>>();
}

/// A refused growth leaves a string, a vector and a table as they were.
#[test]
fn a_refused_growth_leaves_the_original_unchanged() -> Result<(), StorageError> {
    let mut account = Ceiling(usize::MAX);
    let mut memory = Memory::new(&mut account);
    let mut text = memory.string("original")?;
    let mut values = memory.collect([1_u32, 2, 3, 4])?;
    let mut table = OrderedTable::default();
    table.insert(1, 10, &mut memory)?;
    let live = memory.admitted_bytes();
    memory.admission_mut().0 = live;

    let refused = Err(StorageError::AdmissionFailed);
    assert_eq!(memory.push_str(&mut text, "!"), refused);
    assert_eq!(memory.push(&mut values, 5), refused);
    assert_eq!(table.insert(2, 20, &mut memory).map(drop), refused);

    assert_eq!((text.as_str(), text.capacity()), ("original", 8));
    assert_eq!(
        (values.as_slice(), values.capacity()),
        (&[1, 2, 3, 4][..], 4)
    );
    assert!(table.ordered().eq([(&1, &10)]));
    assert_eq!(memory.admitted_bytes(), live);
    Ok(())
}

/// A request that no address space holds is a typed refusal, not a stop.
#[test]
#[cfg(target_pointer_width = "64")]
#[cfg_attr(
    miri,
    ignore = "Miri aborts an allocation it cannot satisfy instead of returning a refusal"
)]
fn shared_buffers_of_an_impossible_size_are_refused_and_refunded() {
    let mut resident = Resident;
    let mut memory = Memory::new(&mut resident);
    let capacity = usize::try_from(isize::MAX).unwrap() / 4;
    let refused = SharedBuffer::new_array_with_memory(2, capacity, 0_u8, &mut memory);
    assert_eq!(refused.map(drop), Err(StorageError::AllocationFailed));
    assert_eq!(memory.admitted_bytes(), 0);
}

#[test]
fn the_growth_policies_double_or_add_a_quarter() {
    assert_eq!(growth_capacity::<u8>(0, 1), Ok(8));
    assert_eq!(growth_capacity::<u32>(0, 1), Ok(4));
    assert_eq!(growth_capacity::<[u8; 1025]>(0, 1), Ok(1));
    assert_eq!(growth_capacity::<u32>(100, 101), Ok(200));
    assert_eq!(growth_capacity::<u32>(100, 100), Ok(100));
    assert_eq!(growth_capacity::<u32>(4, 9), Ok(9));
    assert_eq!(bounded_growth_capacity::<u32>(0, 1), Ok(4));
    assert_eq!(bounded_growth_capacity::<u32>(4, 5), Ok(8));
    assert_eq!(bounded_growth_capacity::<u32>(100, 101), Ok(125));
    assert_eq!(bounded_growth_capacity::<u32>(100, 300), Ok(300));
    for policy in [growth_capacity::<u8>, bounded_growth_capacity::<u8>] {
        assert_eq!(
            policy(usize::MAX - 1, usize::MAX),
            Err(StorageError::SizeOverflow)
        );
    }
}

#[derive(Default)]
struct Steps {
    units: Vec<u64>,
    budget: Option<usize>,
}

impl Admission for Steps {
    fn progress_enabled(&self) -> bool {
        true
    }
    fn checkpoint(&mut self, units: u64) -> Result<(), StorageError> {
        if self.budget == Some(self.units.len()) {
            return Err(StorageError::AdmissionFailed);
        }
        self.units.push(units);
        Ok(())
    }
    fn resize(&mut self, _: usize) -> Result<(), StorageError> {
        Ok(())
    }
}

/// A copy asks before each piece of at most 256 bytes and never splits a
/// character, and a refused step keeps the original.
#[test]
fn a_long_copy_reports_progress_in_steps_of_256_bytes() {
    let mut steps = Steps::default();
    let mut memory = Memory::new(&mut steps);
    let text = String::from("x") + &"é".repeat(300);
    let mut copy = memory.string_with_progress(&text).unwrap();
    assert_eq!(copy, text);
    assert_eq!(memory.admission().units, [0, 255, 256, 90]);

    let units = &mut memory.admission_mut().units;
    units.clear();
    let mut values: Vec<u64> = (0..70).collect();
    memory.add_bytes(values.capacity() * 8).unwrap();
    memory.reserve(&mut values, 100).unwrap();
    assert!(values.iter().copied().eq(0..70));
    assert_eq!(memory.admitted_bytes(), copy.capacity() + 100 * 8);
    assert_eq!(memory.admission().units, [256, 256, 48]);

    memory.admission_mut().budget = Some(4);
    let refused = memory.reserve_string(&mut copy, 2000);
    assert_eq!(refused, Err(StorageError::AdmissionFailed));
    assert_eq!(
        (copy.as_str(), copy.capacity()),
        (text.as_str(), text.len())
    );
}

/// Writes every event of a visit into one line.
#[derive(Default)]
struct Line(String);

impl<'e> ErrorVisitor<'e> for Line {
    fn variant(&mut self, code: &'static str) {
        self.0.push_str(code);
    }
    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'e>) {
        let name = name.unwrap_or("-");
        match value {
            ErrorValue::Code(code) => write!(self.0, " {name}={code}").unwrap(),
            ErrorValue::Unsigned(count) => write!(self.0, " {name}={count}").unwrap(),
            ErrorValue::Cause(cause) => {
                write!(self.0, " {name}=(").unwrap();
                cause.visit(self);
                self.0.push(')');
            }
            _ => panic!("no refusal has a field of another kind"),
        }
    }
    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {
        panic!("no refusal has a list");
    }
    fn end_list(&mut self) {}
    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {
        panic!("no refusal has a record");
    }
    fn end_record(&mut self) {}
}

/// The codes, fields and texts are stable. A failed shared allocation and a
/// failed clone are two types with two codes.
#[test]
fn each_refusal_keeps_its_code_fields_and_text() {
    fn check(error: &(impl std::error::Error + StructuredError), line: &str, text: &str) {
        let mut visitor = Line::default();
        error.visit(&mut visitor);
        assert_eq!(
            (visitor.0.as_str(), error.to_string().as_str()),
            (line, text)
        );
    }
    let full = CapacityError::check("records", 1 << 64, u64::MAX.into()).unwrap_err();
    check(
        &full,
        "capacity-exceeded space=records attempted=18446744073709551616 limit=18446744073709551615",
        "records capacity exhausted: attempted 18446744073709551616, limit 18446744073709551615",
    );
    assert_eq!(
        CapacityError::slot("records", u64::MAX, u64::MAX),
        Err(full)
    );
    assert_eq!(CapacityError::slot("records", 6, 7), Ok(6));
    check(
        &StorageError::from(CapacityError::new("rows", 2, 1)),
        "storage-capacity cause=(capacity-exceeded space=rows attempted=2 limit=1)",
        "rows capacity exhausted: attempted 2, limit 1",
    );
    for (error, code, text) in [
        (
            StorageError::SizeOverflow,
            "storage-size-overflow",
            "native allocation layout overflow",
        ),
        (
            StorageError::AllocationFailed,
            "storage-allocation-failed",
            "native destination allocation failed",
        ),
        (
            StorageError::AdmissionFailed,
            "storage-admission-failed",
            "native workspace admission refused",
        ),
        (
            StorageError::FormattingFailed,
            "storage-formatting-failed",
            "native diagnostic formatting failed",
        ),
    ] {
        check(&error, code, text);
    }
    check(
        &SharedAllocError,
        "shared-allocation-failed",
        "shared owner allocation failed",
    );
    check(
        &SharedCloneError,
        "shared-reference-count-overflow",
        "shared owner reference count overflow",
    );
}

#[test]
fn a_bulk_reservation_covers_vacancies_and_preserves_live_slots() {
    let pairs = || (0..9).map(|key| (key, key));
    let mut account = Ceiling(usize::MAX);
    let mut memory = Memory::new(&mut account);
    let mut table = OrderedTable::default();
    table.reserve(9, &mut memory).unwrap();
    let bytes = memory.admitted_bytes();
    memory.admission_mut().0 = bytes;
    for (key, value) in pairs() {
        assert_eq!(table.insert(key, value, &mut memory), Ok(None));
    }
    let first = table.first_slot().unwrap();
    table.remove(&4);
    table.reserve(1, &mut memory).unwrap();
    assert_eq!(
        table.reserve(2, &mut memory),
        Err(StorageError::AdmissionFailed)
    );
    assert_eq!(
        table.reserve(usize::MAX, &mut memory),
        Err(StorageError::SizeOverflow)
    );
    assert_eq!(table.at_slot(first), Some((&0, &0)));
    assert_eq!(table.storage_bytes(), Ok(bytes));
    table.release(&mut memory).unwrap();
    memory.admission_mut().0 = bytes - 1;
    assert_eq!(
        OrderedTable::from_sorted(pairs(), &mut memory).unwrap_err(),
        SortedError::Storage(StorageError::AdmissionFailed)
    );
    assert_eq!(memory.admitted_bytes(), 0);
    memory.admission_mut().0 = bytes;
    let table = OrderedTable::from_sorted(pairs(), &mut memory).unwrap();
    assert_eq!(memory.admitted_bytes(), bytes);
    table.release(&mut memory).unwrap();
    memory.admission_mut().0 = usize::MAX;
    let table = OrderedTable::from_sorted(pairs().filter(|_| true), &mut memory).unwrap();
    assert_eq!(table.storage_bytes(), Ok(memory.admitted_bytes()));
    let clone = table.try_clone(&mut memory).unwrap();
    assert!(clone.ordered().map(|(&k, &v)| (k, v)).eq(pairs()));
    clone.release(&mut memory).unwrap();
    table.release(&mut memory).unwrap();
    assert_eq!(memory.admitted_bytes(), 0);
}
