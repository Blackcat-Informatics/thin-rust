// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Fill an ordered table until its account refuses, find it unchanged, and go on
//! with the space that it already holds.

#![forbid(unsafe_code)]

use thin_rust_allocation::{Ceiling, Memory, OrderedTable, SortedError, StorageError};

fn main() -> Result<(), StorageError> {
    let mut account = Ceiling(1024);
    let mut memory = Memory::new(&mut account);
    let mut table = OrderedTable::default();

    // Keys arrive in falling order. The first insertion that would need more
    // than the ceiling is refused with a typed error.
    let mut key = 100_u32;
    let refusal = loop {
        match table.insert(key, key * 2, &mut memory) {
            Ok(previous) => assert_eq!(previous, None),
            Err(refusal) => break refusal,
        }
        key -= 1;
    };
    assert_eq!(refusal, StorageError::AdmissionFailed);

    // The refused key is absent, and every earlier one is in its place.
    let stored = table.len();
    assert!(stored > 0);
    assert_eq!(table.get(&key), None);
    assert!(table.ordered().map(|(key, _)| *key).eq(key + 1..=100));
    assert!(table.ordered().all(|(key, value)| *value == key * 2));
    assert_eq!(table.storage_bytes(), Ok(memory.admitted_bytes()));

    // A replacement and a freed slot need no new storage.
    assert_eq!(table.insert(100, 0, &mut memory), Ok(Some(200)));
    assert_eq!(table.remove(&99), Some(198));
    assert_eq!(table.insert(key, 1, &mut memory), Ok(None));
    assert_eq!(table.len(), stored);
    assert_eq!(table.first_key_value(), Some((&key, &1)));

    table.release(&mut memory)?;
    assert_eq!(memory.admitted_bytes(), 0);
    let Ok(mut sorted) = OrderedTable::from_sorted([(1, 2), (3, 6), (5, 10)], &mut memory) else {
        unreachable!("three entries fit")
    };
    sorted.reserve(1, &mut memory)?;
    assert_eq!(sorted.insert(2, 4, &mut memory), Ok(None));
    assert!(sorted.ordered().map(|(key, _)| *key).eq([1, 2, 3, 5]));
    sorted.release(&mut memory)?;
    assert!(matches!(
        OrderedTable::from_sorted([(1, ()), (1, ())], &mut memory),
        Err(SortedError::OutOfOrder { index: 1 })
    ));
    assert_eq!(memory.admitted_bytes(), 0);
    Ok(())
}
