// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The contract of a pool with scoped threads, the safe base path.

#![forbid(unsafe_code)]
#![cfg(not(target_family = "wasm"))]
#![expect(
    clippy::expect_used,
    reason = "a test reports a broken precondition by a panic"
)]

mod cases;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, mpsc};

use thin_rust_par::{Pool, PoolBuilder, PoolError};

/// A broadcast that finds a worker in use returns `BroadcastWorkersBusy`.
const REFUSES_WHEN_BUSY: bool = true;

const fn builder(threads: usize) -> PoolBuilder {
    Pool::builder(threads).scoped()
}

/// Both broadcast routes from outside `pool` are refused, and no callback runs.
fn assert_refused(pool: &Pool) {
    let ran = AtomicUsize::new(0);
    let count = |_| ran.fetch_add(1, Ordering::SeqCst);
    assert!(matches!(
        pool.broadcast(count),
        Err(PoolError::BroadcastWorkersBusy)
    ));
    assert!(matches!(
        pool.install(|| thin_rust_par::broadcast(count))
            .expect("one worker is free"),
        Err(PoolError::BroadcastWorkersBusy)
    ));
    assert_eq!(ran.load(Ordering::SeqCst), 0);
}

fn assert_serves(pool: &Pool) {
    let seen = pool.broadcast(|index| index).expect("the pool is idle");
    assert_eq!(seen, (0..pool.threads()).collect::<Vec<_>>());
}

/// While an install holds one worker, a broadcast is refused at once. The start handler does
/// not run for the outside call that is refused, and the pool serves the next broadcast.
#[test]
fn a_broadcast_is_refused_while_an_install_holds_a_worker() {
    let started = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&started);
    let with_handler = builder(3).start_handler(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    for builder in [builder(3), with_handler] {
        let pool = builder.build().expect("pool");
        let (running, is_running) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let pool = &pool;
            scope.spawn(move || {
                pool.install(move || {
                    running.send(()).expect("the test waits");
                    released.recv().expect("the test releases");
                })
                .expect("install");
            });
            is_running.recv().expect("the install runs");
            let before = started.load(Ordering::SeqCst);
            assert!(matches!(
                pool.broadcast(|index| index),
                Err(PoolError::BroadcastWorkersBusy)
            ));
            assert_eq!(started.load(Ordering::SeqCst), before);
            assert_refused(pool);
            release.send(()).expect("the install waits");
        });
        assert_serves(&pool);
    }
}

/// Two outside broadcasts at one time: the one that holds the workers completes, and the
/// other is refused. An idle pool then serves a broadcast again, also after a callback panic.
#[test]
fn a_second_broadcast_is_refused_and_the_pool_recovers() {
    let pool = builder(3).build().expect("pool");
    let (running, is_running) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let released = std::sync::Mutex::new(released);
    std::thread::scope(|scope| {
        let (pool, released) = (&pool, &released);
        let first = scope.spawn(move || {
            pool.broadcast(|index| {
                if index == 0 {
                    running.send(()).expect("the test waits");
                    released
                        .lock()
                        .expect("lock")
                        .recv()
                        .expect("the test releases");
                }
                index
            })
        });
        is_running.recv().expect("the broadcast runs");
        assert!(matches!(
            pool.broadcast(|index| index),
            Err(PoolError::BroadcastWorkersBusy)
        ));
        release.send(()).expect("the broadcast waits");
        let seen = first.join().expect("no panic").expect("it held the pool");
        assert_eq!(seen, vec![0, 1, 2]);
    });
    assert_serves(&pool);

    let panicked = catch_unwind(AssertUnwindSafe(|| {
        pool.broadcast(|index| assert!(index != 1, "worker one failed"))
    }));
    assert!(panicked.is_err());
    assert_serves(&pool);
}

/// The first closure of a `join` is refused a broadcast while the second runs on a worker.
#[test]
fn a_broadcast_beside_a_running_second_closure_is_refused() {
    let pool = builder(2).build().expect("pool");
    let (running, is_running) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let (first, ()) = pool
        .install(move || {
            thin_rust_par::join(
                move || {
                    is_running.recv().expect("the second closure runs");
                    let result = thin_rust_par::broadcast(|index| index);
                    release.send(()).expect("the second closure waits");
                    result
                },
                move || {
                    running.send(()).expect("the first closure waits");
                    released.recv().expect("the first closure releases");
                },
            )
        })
        .expect("install");
    assert!(matches!(first, Err(PoolError::BroadcastWorkersBusy)));
    assert_serves(&pool);
}

/// While every callback of a broadcast runs, no worker is free: a nested `join` runs both
/// closures on its own worker, so no two running threads share an index, and a nested
/// broadcast is refused. The barriers keep all callbacks running around the nested calls.
#[test]
fn work_nested_in_a_broadcast_shares_no_index() {
    let pool = builder(3).build().expect("pool");
    let all = Barrier::new(3);
    let seen = pool
        .broadcast(|_| {
            let report = || {
                (
                    thin_rust_par::current_thread_index(),
                    std::thread::current().id(),
                )
            };
            all.wait();
            let nested = thin_rust_par::broadcast(|inner| inner);
            let pair = thin_rust_par::join(report, report);
            all.wait();
            (nested, report(), pair)
        })
        .expect("the pool is idle");
    for (index, (nested, own, pair)) in seen.into_iter().enumerate() {
        assert!(matches!(nested, Err(PoolError::BroadcastInsidePlan)));
        assert_eq!(own.0, Some(index));
        assert_eq!(pair, (own, own));
    }
}
