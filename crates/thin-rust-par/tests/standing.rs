// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The contract of a pool with standing threads, which the kernel module serves.

#![forbid(unsafe_code)]
#![cfg(not(target_family = "wasm"))]
#![expect(
    clippy::expect_used,
    reason = "a test reports a broken precondition by a panic"
)]

mod cases;

use std::sync::mpsc;

use thin_rust_par::{Pool, PoolBuilder};

/// A broadcast that finds a worker in use waits for it.
const REFUSES_WHEN_BUSY: bool = false;

const fn builder(threads: usize) -> PoolBuilder {
    Pool::builder(threads)
}

/// A broadcast that meets a worker in use is not refused: it runs on the other workers, and
/// completes when that worker is free. Here the install ends only after a callback has run.
#[test]
fn a_broadcast_waits_for_a_worker_that_an_install_holds() {
    let pool = builder(3).build().expect("pool");
    let (running, is_running) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let pool = &pool;
        scope.spawn(move || {
            pool.install(move || {
                running.send(()).expect("the test waits");
                released.recv().expect("a callback releases");
            })
            .expect("install");
        });
        is_running.recv().expect("the install runs");
        let release = std::sync::Mutex::new(Some(release));
        let seen = pool
            .broadcast(|index| {
                if let Some(release) = release.lock().expect("lock").take() {
                    release.send(()).expect("the install waits");
                }
                index
            })
            .expect("a standing pool waits");
        assert_eq!(seen, vec![0, 1, 2]);
    });
}
