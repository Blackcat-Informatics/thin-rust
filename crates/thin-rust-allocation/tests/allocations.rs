// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What every public operation asks of the allocator, and when an owner gives its
//! storage back.

#![forbid(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::collections::BinaryHeap;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_allocation::{
    CapacityError, Ceiling, Memory, OrderedTable, OwnedAdmission, OwnedText, Resident, Shared,
    SharedBuffer, SharedOwned, SharedText, StorageError, increment_count, retain_native_cause,
    try_boxed, try_boxed_one,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// New allocations, resized ones, and the greatest live total.
fn cost<T>(operation: impl FnOnce() -> T) -> (u64, u64, i64) {
    let window = CurrentThreadWindow::open();
    drop(operation());
    let seen = window.close_detailed();
    assert_eq!(seen.measurement.retained_bytes, 0, "nothing stays behind");
    (
        seen.fresh_allocations,
        seen.reallocations,
        seen.measurement.peak_working_bytes,
    )
}

/// Whether this build holds the base path alone.
const BASE: bool = cfg!(any(target_family = "wasm", thin_rust_allocation_base));

/// The figure of the kernel or of the base path, whichever this build holds.
const fn on(kernel: i64, base: i64) -> i64 {
    if BASE { base } else { kernel }
}

type Operation = fn(&mut Memory<'_, Resident>) -> Result<(), StorageError>;

#[test]
fn a_charged_buffer_takes_one_allocation_or_one_resize() {
    let operations: [(&str, u64, u64, Operation); 19] = [
        ("string", 1, 0, |m| m.string("text").map(drop)),
        ("string_with_progress", 1, 0, |m| {
            m.string_with_progress("text").map(drop)
        }),
        ("push_str", 1, 0, |m| m.push_str(&mut String::new(), "text")),
        ("push_char", 1, 0, |m| m.push_char(&mut String::new(), 'x')),
        ("append_text", 1, 0, |m| {
            m.append_text(&mut String::new(), |out| out.push_str("text"))
        }),
        ("format", 1, 0, |m| m.format(&12).map(drop)),
        ("format_with_progress", 1, 0, |m| {
            m.format_with_progress(&12).map(drop)
        }),
        ("reserve", 1, 0, |m| m.reserve(&mut Vec::<u64>::new(), 9)),
        ("push", 1, 1, |m| {
            let mut values = Vec::new();
            (0..5_u64).try_for_each(|value| m.push(&mut values, value))
        }),
        ("push_copy_with_progress", 1, 0, |m| {
            m.push_copy_with_progress(&mut Vec::new(), 1_u64)
        }),
        ("collect", 1, 0, |m| m.collect(0..100_u64).map(drop)),
        ("extend", 1, 1, |m| m.extend(&mut Vec::new(), 0..5_u64)),
        ("append", 1, 0, |m| {
            let source = m.collect(0..5_u64)?;
            m.append(&mut Vec::new(), source)
        }),
        ("sort_by", 3, 0, |m| {
            let mut values = m.collect([3_u64, 1, 2])?;
            m.sort_by(&mut values, Ord::cmp)
        }),
        ("push_heap", 1, 0, |m| {
            m.push_heap(&mut BinaryHeap::new(), 1_u64)
        }),
        ("boxed_slice, exact", 1, 0, |m| {
            let values = m.collect(0..5_u64)?;
            m.boxed_slice(values).map(drop)
        }),
        ("boxed_slice, spare", 2, 0, |m| {
            let mut values = Vec::new();
            m.push(&mut values, 1_u64)?;
            m.boxed_slice(values).map(drop)
        }),
        (
            "boxed_slice, 1024 bytes and spare",
            if BASE { 2 } else { 1 },
            u64::from(!BASE),
            |m| {
                let mut values = Vec::new();
                m.reserve(&mut values, 200)?;
                values.resize(128, 1_u64);
                m.boxed_slice(values).map(drop)
            },
        ),
        ("shared buffers", if BASE { 1 + 2 * 3 } else { 2 }, 0, |m| {
            SharedBuffer::new_array_with_memory(3, 5, 0_u64, m).map(drop)
        }),
    ];
    for (name, fresh, resized, operation) in operations {
        let (seen_fresh, seen_resized, _) = cost(|| {
            assert_eq!(operation(&mut Memory::new(&mut Resident)), Ok(()), "{name}");
        });
        assert_eq!((seen_fresh, seen_resized), (fresh, resized), "{name}");
    }
}

/// The kernel requests the bytes that the account admits, and the base path more.
#[test]
fn an_array_of_shared_buffers_requests_what_it_charges() {
    fn check<T: Copy + Default>() {
        for (buffers, capacity) in [(1, 0), (2, 3), (1024, 1), (3, 100)] {
            let charged = SharedBuffer::<T>::required_bytes(buffers, capacity).unwrap();
            let mut account = Ceiling(charged);
            let mut memory = Memory::new(&mut account);
            let window = CurrentThreadWindow::open();
            let made =
                SharedBuffer::new_array_with_memory(buffers, capacity, T::default(), &mut memory);
            let requested = window.close_detailed().measurement.requested_bytes;
            assert_eq!(made.map(|all| all.len()), Ok(buffers));
            assert_eq!(memory.admitted_bytes(), charged);
            assert!(BASE || requested == charged as u64, "{requested} {charged}");
        }
    }
    #[derive(Clone, Copy, Default)]
    #[repr(align(64))]
    struct Line([u8; 3]);
    assert_eq!(Line::default().0, [0; 3]);
    check::<u8>();
    check::<u64>();
    check::<Line>();
}

/// Peaks are those of a value of 64 bytes. An owner on the kernel takes one block
/// of the value and its count. On the base path it takes the value and a control
/// block.
#[test]
fn an_owner_takes_the_value_and_one_small_block() {
    const WORD: i64 = size_of::<usize>().cast_signed() as i64;
    let value = [7_u64; 8];
    let blocks = if BASE { 2 } else { 1 };
    assert_eq!(cost(|| try_boxed_one(value).unwrap()), (1, 0, 64));
    assert_eq!(cost(|| try_boxed(value).unwrap()), (blocks, 0, 64));
    assert_eq!(
        cost(|| Memory::new(&mut Resident).boxed(value).unwrap()),
        (blocks, 0, 64)
    );
    assert_eq!(
        cost(|| Shared::try_new(value).unwrap()),
        (blocks, 0, 64 + on(1, 3) * WORD)
    );
    assert_eq!(
        cost(|| Shared::try_new(()).unwrap()),
        (1, 0, on(1, 3) * WORD)
    );
    assert_eq!(
        cost(|| SharedOwned::try_from_admitted(value, Resident).unwrap()),
        (blocks, 0, 64 + on(1, 4) * WORD)
    );
    assert_eq!(
        cost(|| SharedText::try_from_admitted(String::new(), Resident).unwrap()),
        (blocks, 0, on(4, 7) * WORD)
    );
    assert_eq!(
        cost(|| retain_native_cause(StorageError::SizeOverflow).unwrap()).0,
        2 * blocks
    );
    let shared = Shared::try_new(value).unwrap();
    assert_eq!(cost(|| shared.clone().into_view(|all| all)).0, blocks - 1);
    let view = shared.into_view(|all| all);
    assert_eq!(cost(|| view.try_project(|all| all.first())).0, blocks - 1);
    assert_eq!(cost(|| view.try_project(|all| all.get(8))).0, 0);
}

#[test]
fn clones_reads_and_accounts_allocate_nothing() {
    let shared = Shared::try_new([1_u8; 9]).unwrap();
    let view = shared.clone().into_view(|all| &all[1]);
    let owned = SharedOwned::try_from_admitted([1_u8; 9], Resident).unwrap();
    let text = SharedText::try_from_admitted("text".into(), Resident).unwrap();
    let spelling = OwnedText::from(text.clone());
    let mut buffers =
        SharedBuffer::new_array_with_memory(2, 5, 0_u64, &mut Memory::new(&mut Resident)).unwrap();
    let mut memory_owner = OwnedAdmission::new(Resident);
    let seen = cost(|| {
        assert!(Shared::ptr_eq(&shared.clone(), &view.owner()));
        assert_eq!((shared.strong_count(), *view.clone()), (2, 1));
        assert_eq!(owned.try_clone().map(|all| all[0]), Ok(1));
        assert_eq!(text.try_clone().map(|text| text.owned_capacity()), Ok(4));
        assert_eq!(&*SharedText::from_static("name"), "name");
        assert_eq!(&*spelling.clone(), "text");
        assert_eq!(buffers[1].try_clone().map(|buffer| buffer.len()), Ok(0));
        let mut words = buffers[0].get_mut().unwrap();
        words.resize(5, 1);
        words.clear();
        words.push(2);
        assert_eq!((words.pop(), words.pop()), (Some(2), None));
        let mut memory = Memory::new(&mut memory_owner);
        assert_eq!(memory.add_bytes(9), Ok(()));
        assert_eq!(memory.scope(|_| Ok(1)), Ok(1));
        assert_eq!(memory.release_bytes(9), Ok(()));
        assert_eq!(increment_count(&mut 1), Ok(()));
        assert!(CapacityError::check("rows", 2, 1).is_err());
    });
    assert_eq!(seen, (0, 0, 0));
}

#[test]
fn a_table_allocates_only_where_its_slots_grow() {
    let mut account = Resident;
    let mut memory = Memory::new(&mut account);
    let mut table = OrderedTable::default();
    for key in 0..4_u32 {
        table.insert(key, key, &mut memory).unwrap();
    }
    let seen = cost(|| {
        assert_eq!(table.remove(&1), Some(1));
        assert_eq!(table.insert(9, 9, &mut memory), Ok(None));
        assert_eq!(table.get(&9), Some(&9));
        assert_eq!(table.ordered().rev().count(), 4);
        assert_eq!(table.range(2..9).count(), 2);
        assert_eq!(table.pop_first(), Some((0, 0)));
        let entry = table.prepare_insert(5, &mut memory, |a, b| Ok::<_, StorageError>(a.cmp(b)));
        entry.unwrap().publish(5);
    });
    assert_eq!(seen, (0, 0, 0));
    assert_eq!(cost(|| table.try_clone(&mut memory).unwrap()).0, 1);
    let grown = CurrentThreadWindow::open();
    table.insert(10, 10, &mut memory).unwrap();
    let grown = grown.close_detailed();
    assert_eq!((grown.fresh_allocations, grown.reallocations), (0, 1));
}

thread_local! {
    static WINDOW: RefCell<Option<CurrentThreadWindow>> = const { RefCell::new(None) };
    static LIVE: Cell<i64> = const { Cell::new(-1) };
}

/// Records how many bytes are live when it is destroyed.
struct Witness;

impl Drop for Witness {
    fn drop(&mut self) {
        let live = WINDOW.with_borrow(|open| open.as_ref().map(|w| w.sample().retained_bytes));
        LIVE.set(live.unwrap_or(-1));
    }
}

/// A value or an owner that refunds an account does it for freed storage.
#[test]
fn the_last_owner_frees_its_storage_before_it_destroys_the_value() {
    fn live_at_destruction<T>(make: impl FnOnce() -> T) -> i64 {
        WINDOW.set(Some(CurrentThreadWindow::open()));
        let owner = make();
        LIVE.set(-1);
        drop(owner);
        WINDOW.set(None);
        LIVE.get()
    }
    let shared = || Shared::try_new((Witness, [0_u64; 8])).unwrap();
    // The base path gives back the control block, which no account sees, last.
    let word = i64::try_from(size_of::<usize>()).unwrap();
    assert_eq!(live_at_destruction(shared), on(0, 3) * word);
    let owned = || SharedOwned::try_from_admitted([0_u64; 8], Witness).unwrap();
    assert_eq!(live_at_destruction(owned), on(0, 4) * word);
}

#[test]
fn sorted_tables_use_a_single_allocation_and_traverse_without_scratch() {
    let mut account = Resident;
    let mut memory = Memory::new(&mut account);
    let window = CurrentThreadWindow::open();
    let mut table =
        OrderedTable::from_sorted((0..1024).map(|key| (key, key * 2)), &mut memory).unwrap();
    let seen = window.close_detailed();
    assert_eq!((seen.fresh_allocations, seen.reallocations), (1, 0));
    assert_eq!(
        seen.measurement.requested_bytes,
        memory.admitted_bytes() as u64
    );
    let seen = cost(|| {
        let mut values = table.ordered();
        assert_eq!(values.next(), Some((&0, &0)));
        assert_eq!(values.next_back(), Some((&1023, &2046)));
        assert_eq!(values.map(|(_, value)| *value).sum::<i32>(), 1022 * 1023);
        assert!(
            table
                .range(100..999)
                .rev()
                .map(|(key, _)| *key)
                .eq((100..999).rev())
        );
        assert_eq!(table.remove(&512), Some(1024));
        assert_eq!(table.insert(1024, 2048, &mut memory), Ok(None));
        assert!(
            table
                .ordered()
                .map(|(key, _)| *key)
                .eq((0..=1024).filter(|key| *key != 512))
        );
    });
    assert_eq!(seen, (0, 0, 0));
    table.release(&mut memory).unwrap();
    assert_eq!(memory.admitted_bytes(), 0);
}
