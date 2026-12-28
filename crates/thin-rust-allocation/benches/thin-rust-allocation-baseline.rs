// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time the owners and buffers beside the forms of the standard library.
//!
//! Each benchmark is named `allocation/<work>/<form>`. `kernel` is this crate with
//! its native forms and `base` is this crate on the safe path alone, which the flag
//! `--cfg thin_rust_allocation_base` selects, so a run of each build gives both forms.
//! `standard` is the infallible, uncharged form of the standard library for the same
//! work, which the run of the base path leaves out. A time covers everything that an
//! operation needs: the vector that a freeze or a growth starts with is made, and every
//! result is released, within it. Each result is checked once before its group is timed.

#![forbid(unsafe_code)]
#![expect(clippy::unwrap_used, reason = "a refusal ends the measurement")]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use thin_rust_allocation::{
    Admission, Memory, OrderedTable, Resident, Shared, SharedBuffer, SharedOwned, StorageError,
    try_boxed, try_boxed_one,
};
use thin_rust_testkit::bench::{
    Bench, BenchmarkGroup, BenchmarkId, bench_group, bench_main, black_box,
};

const FORM: &str = if cfg!(any(target_family = "wasm", thin_rust_allocation_base)) {
    "base"
} else {
    "kernel"
};
const STANDARD: &str = "standard";
/// A value of 64 bytes.
type Value = [u64; 8];
const VALUE: Value = [7; 8];

/// An account that accepts every step and every total, and asks for progress.
struct Steps;

impl Admission for Steps {
    fn progress_enabled(&self) -> bool {
        true
    }
    fn checkpoint(&mut self, units: u64) -> Result<(), StorageError> {
        black_box(units);
        Ok(())
    }
    fn resize(&mut self, live: usize) -> Result<(), StorageError> {
        black_box(live);
        Ok(())
    }
}

fn group(c: &mut Bench) -> BenchmarkGroup<'_> {
    // Both paths run some rows of the same name, so each has a group of its own.
    let mut group = c.benchmark_group(if FORM == "base" {
        "allocation-base"
    } else {
        "allocation"
    });
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(40));
    group.measurement_time(Duration::from_millis(100));
    group
}

fn row<T>(group: &mut BenchmarkGroup<'_>, work: &str, form: &str, mut routine: impl FnMut() -> T) {
    if FORM == "base" && form == STANDARD {
        return;
    }
    group.bench_function(BenchmarkId::new(work, form), |b| b.iter(&mut routine));
}

fn owners(c: &mut Bench) {
    let mut group = group(c);
    let shared = Shared::try_new(VALUE).unwrap();
    let counted = Arc::new(VALUE);
    let owned = SharedOwned::try_from_admitted(VALUE, Resident).unwrap();
    let view = shared.clone().into_view(|all| &all[3]);
    assert_eq!((shared[3], owned[3], *view), (7, 7, 7));

    row(&mut group, "box 64 bytes", FORM, || {
        try_boxed(black_box(VALUE))
    });
    row(&mut group, "box 64 bytes", "array", || {
        try_boxed_one(black_box(VALUE))
    });
    row(&mut group, "box 64 bytes", STANDARD, || {
        Box::new(black_box(VALUE))
    });
    row(&mut group, "share 64 bytes", FORM, || {
        Shared::try_new(black_box(VALUE))
    });
    row(&mut group, "share 64 bytes", "with owner", || {
        SharedOwned::try_from_admitted(black_box(VALUE), Resident)
    });
    row(&mut group, "share 64 bytes", STANDARD, || {
        Arc::new(black_box(VALUE))
    });
    row(&mut group, "clone", FORM, || black_box(&shared).clone());
    row(&mut group, "clone", "with owner", || {
        black_box(&owned).clone()
    });
    row(&mut group, "clone", STANDARD, || {
        Arc::clone(black_box(&counted))
    });
    row(&mut group, "read", FORM, || black_box(&shared)[3]);
    row(&mut group, "read", "with owner", || black_box(&owned)[3]);
    row(&mut group, "read", "view", || **black_box(&view));
    row(&mut group, "read", STANDARD, || black_box(&counted)[3]);
    group.finish();
}

fn freeze<S: Admission>(mut account: S, values: Vec<u64>) -> Box<[u64]> {
    let live = values.capacity() * size_of::<u64>();
    let mut memory = Memory::resume(&mut account, live);
    memory.boxed_slice(values).unwrap()
}

fn grow<S: Admission>(mut account: S, mut values: Vec<u64>) -> Vec<u64> {
    let live = values.capacity() * size_of::<u64>();
    let doubled = values.capacity() * 2;
    let mut memory = Memory::resume(&mut account, live);
    memory.reserve(&mut values, doubled).unwrap();
    values
}

fn buffers(c: &mut Bench) {
    let mut group = group(c);
    for count in [16_usize, 1024] {
        // The vector holds a quarter more than it uses.
        let filled = || {
            let mut values = Vec::with_capacity(count + count / 4);
            values.extend(0..black_box(count) as u64);
            black_box(values)
        };
        assert_eq!(freeze(Resident, filled()).len(), count);
        let work = format!("freeze {count} words");
        row(&mut group, &work, FORM, || freeze(Resident, filled()));
        row(&mut group, &work, STANDARD, || filled().into_boxed_slice());
        let work = format!("grow {count} words");
        row(&mut group, &work, FORM, || grow(Resident, filled()));
        row(&mut group, &work, "with progress", || grow(Steps, filled()));
    }
    row(&mut group, "push 1024 words", FORM, || {
        let mut account = Resident;
        let mut memory = Memory::new(&mut account);
        let mut values = Vec::new();
        for value in 0..1024_u64 {
            memory.push(&mut values, black_box(value)).unwrap();
        }
        values
    });
    row(&mut group, "push 1024 words", STANDARD, || {
        let mut values = Vec::new();
        for value in 0..1024_u64 {
            values.push(black_box(value));
        }
        values
    });
    row(&mut group, "push 200 texts of 9 bytes", FORM, || {
        let mut account = Resident;
        let mut memory = Memory::new(&mut account);
        let mut text = String::new();
        for _ in 0..200 {
            memory.push_str(&mut text, black_box("nine char")).unwrap();
        }
        text
    });
    row(&mut group, "push 200 texts of 9 bytes", STANDARD, || {
        let mut text = String::new();
        for _ in 0..200 {
            text.push_str(black_box("nine char"));
        }
        text
    });
    for (count, words) in [(8, 17), (64, 4)] {
        let work = format!("{count} shared buffers of {words} words");
        row(&mut group, &work, FORM, || {
            let mut account = Resident;
            let mut memory = Memory::new(&mut account);
            SharedBuffer::new_array_with_memory(count, words, black_box(0_u64), &mut memory)
                .unwrap()
        });
    }
    let mut account = Resident;
    let mut memory = Memory::new(&mut account);
    let mut buffer = SharedBuffer::new_array_with_memory(1, 17, 0_u64, &mut memory).unwrap();
    row(&mut group, "fill a shared buffer of 17 words", FORM, || {
        let mut words = buffer[0].get_mut().unwrap();
        words.clear();
        words.resize(17, black_box(3));
        words[16]
    });
    group.finish();
}

fn tables(c: &mut Bench) {
    let mut group = group(c);
    // Every key below 1,024 once, in an order that jumps.
    let keys: Vec<u64> = (0..1024).map(|n| n * 389 % 1024).collect();
    let fill = |memory: &mut Memory<'_, Resident>| {
        let mut table = OrderedTable::default();
        for &key in &keys {
            table.insert(key, key, memory).unwrap();
        }
        table
    };
    let mut account = Resident;
    let mut memory = Memory::new(&mut account);
    let table = fill(&mut memory);
    let map: BTreeMap<u64, u64> = keys.iter().map(|&key| (key, key)).collect();
    assert!(table.ordered().eq(&map));

    let sorted = || (0..1024_u64).map(|key| (key, key));
    let load = || OrderedTable::from_sorted(sorted(), &mut Memory::new(&mut Resident)).unwrap();
    let insert = || {
        let mut account = Resident;
        let mut memory = Memory::new(&mut account);
        let mut table = OrderedTable::default();
        table.reserve(1024, &mut memory).unwrap();
        for (key, value) in sorted() {
            table.insert(key, value, &mut memory).unwrap();
        }
        table
    };
    let bulk = load();
    let incremental = insert();
    assert!(bulk.ordered().eq(&map));
    assert!(incremental.ordered().eq(&map));
    row(&mut group, "sorted 1024 bulk load", FORM, load);
    row(&mut group, "sorted 1024 reserved inserts", FORM, insert);
    row(&mut group, "sorted 1024 contiguous walk", FORM, || {
        bulk.ordered().map(|(_, value)| value).sum::<u64>()
    });
    row(&mut group, "sorted 1024 parent walk", FORM, || {
        incremental.ordered().map(|(_, value)| value).sum::<u64>()
    });

    row(&mut group, "fill a table of 1024", FORM, || {
        fill(&mut Memory::new(&mut Resident))
    });
    row(&mut group, "fill a table of 1024", STANDARD, || {
        keys.iter()
            .map(|&key| (key, key))
            .fold(BTreeMap::new(), |mut map, (key, value)| {
                map.insert(key, value);
                map
            })
    });
    row(&mut group, "find 1024 keys", FORM, || {
        keys.iter()
            .filter_map(|key| table.get(black_box(key)))
            .sum::<u64>()
    });
    row(&mut group, "find 1024 keys", STANDARD, || {
        keys.iter()
            .filter_map(|key| map.get(black_box(key)))
            .sum::<u64>()
    });
    row(&mut group, "walk 1024 keys", FORM, || {
        table.ordered().map(|(_, value)| value).sum::<u64>()
    });
    row(&mut group, "walk 1024 keys", STANDARD, || {
        map.values().sum::<u64>()
    });
    group.finish();
}

bench_group!(benches, owners, buffers, tables);
bench_main!(benches);
