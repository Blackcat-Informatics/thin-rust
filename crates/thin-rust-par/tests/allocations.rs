// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What each public operation allocates, on every thread of the process together.

#![forbid(unsafe_code)]
#![cfg(not(target_family = "wasm"))]

use std::io::Write as _;
use std::ops::ControlFlow;

use thin_rust_alloc_probe::{CountingAllocator, WholeProcessWindow};
use thin_rust_par as par;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// The case of one operation: its name, its allocations and the call.
type Case<'a> = (&'a str, u64, &'a (dyn Fn() + Sync));

/// A plan allocates the state it shares with its helpers and one block of slots, which the
/// result reuses, beside what the callback allocates. `try_map_chunks` reserves its result
/// before it runs a chunk. `join` and the sort allocate nothing on standing threads.
///
/// This is the one test of its binary, so no other test allocates in the window.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the test prints its measurements to standard output"
)]
fn operations_state_their_allocations() {
    const CHUNKS: u64 = 8;
    let items: Vec<u64> = (0..64).collect();
    let unsorted: Vec<u64> = (0..10_000_u64).map(|x| x * 7919 % 10_007).collect();
    let buffer = std::sync::Mutex::new(unsorted.clone());
    let cases: [Case<'_>; 12] = [
        ("for_each_index", 1, &|| par::for_each_index(8, |_| ())),
        ("for_each", 1, &|| par::for_each(&items, |_| ())),
        ("for_each_until", 1, &|| {
            par::for_each_until(&items, |_, _| ControlFlow::Continue(()));
        }),
        ("map_chunks", 2, &|| {
            assert_eq!(par::map_chunks(&items, 8, |_, c| c.len()), [8; 8]);
        }),
        ("map_chunks_init", 2, &|| {
            assert_eq!(
                par::map_chunks_init(&items, 8, || (), |(), _, c| c.len()),
                [8; 8]
            );
        }),
        ("try_map_chunks", 3, &|| {
            let mapped = par::try_map_chunks(&items, 8, |_, c| c.len());
            assert_eq!(mapped.expect("a small plan allocates"), [8; 8]);
        }),
        // One vector for each chunk, and one block to join them in.
        ("map", 4 + CHUNKS, &|| {
            assert_eq!(par::map(&items, |x| x + 1).len(), 64);
        }),
        ("map_init", 4 + CHUNKS, &|| {
            assert_eq!(par::map_init(&items, || (), |(), x| x + 1).len(), 64);
        }),
        // The mutable chunks stand in one more block.
        ("map_mut", 5 + CHUNKS, &|| {
            let mut own = [0_u64; 64];
            assert_eq!(par::map_mut(&mut own, |x| *x + 1).len(), 64);
        }),
        ("join", 0, &|| assert_eq!(par::join(|| 1, || 2), (1, 2))),
        ("sort_unstable_by", 0, &|| {
            let mut buffer = buffer.lock().expect("lock");
            buffer.copy_from_slice(&unsorted);
            par::sort_unstable_by(&mut buffer, Ord::cmp);
            assert!(buffer.is_sorted());
        }),
        ("broadcast", 2, &|| {
            assert_eq!(
                par::broadcast(|index| index).expect("outside a plan"),
                [0, 1]
            );
        }),
    ];
    let (mut measured, mut stated) = (Vec::new(), Vec::new());
    let mut out = std::io::stdout().lock();
    let standing = par::Pool::new(2).expect("two threads");
    let scoped = par::Pool::builder(2).scoped().build().expect("two threads");
    // The workers finish their own setup before the first window opens.
    standing.broadcast(|_| ()).expect("outside a plan");
    for (name, expected, run) in cases {
        let count = |pool: &par::Pool| {
            pool.install(|| {
                run();
                let window = WholeProcessWindow::open();
                run();
                window.close().allocations
            })
            .expect("install")
        };
        let (here, there) = (count(&standing), count(&scoped));
        writeln!(out, "{name}: standing {here}, scoped {there}").expect("standard output");
        measured.push((name, here));
        stated.push((name, expected));
    }
    assert_eq!(measured, stated);
    let window = WholeProcessWindow::open();
    assert_eq!(standing.install(|| 7).expect("install"), 7);
    assert_eq!(
        window.close().allocations,
        1,
        "a call from outside the pool"
    );
}
