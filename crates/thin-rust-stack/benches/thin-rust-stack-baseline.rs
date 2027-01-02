// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time what a check costs, and what one read of the floor saves.
//!
//! `read the floor` is the first check of a thread: the floor is forgotten and read again. It
//! runs on a thread that the program started and on the main thread. `new thread` is
//! what a caller without that read pays to know its floor: `on_stack` around a closure
//! that makes the same check. `mapped stack` is `on_stack_local` around the same check, on
//! the calling thread. A target without a platform call has no such read, and the
//! program says so in place of the two rows. The rows of `1000 levels` recurse with no check, with a check
//! in each, and with a check and a counted level in each, on a stack of `on_stack`.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::time::Duration;

use thin_rust_stack::{
    Context, check_margin, is_low, level, on_stack, on_stack_local, on_stack_scoped,
    replace_context, replace_floor, try_remaining,
};
use thin_rust_testkit::bench::{Bench, BenchmarkGroup, bench_group, bench_main};

const LEVELS: u32 = 1000;
const STACK: usize = 1024 * 1024;

#[inline(never)]
fn plain(levels: u32) -> u32 {
    if levels == 0 {
        return 0;
    }
    black_box(1) + plain(levels - 1)
}

#[inline(never)]
fn checked(levels: u32) -> u32 {
    if levels == 0 || check_margin().is_err() {
        return 0;
    }
    black_box(1) + checked(levels - 1)
}

#[inline(never)]
fn counted(levels: u32) -> u32 {
    let _level = level();
    if levels == 0 || check_margin().is_err() {
        return 0;
    }
    black_box(1) + counted(levels - 1)
}

#[expect(
    clippy::print_stdout,
    reason = "the row of a read that the target lacks"
)]
fn read(group: &mut BenchmarkGroup<'_>, place: &str) {
    // The floor of a new context marks one that is not read yet.
    let kept = replace_context(Context::on_depth(0));
    let unread = replace_floor(0);
    replace_floor(unread);
    match try_remaining() {
        Ok(_) => {
            group.bench_function(format!("read the floor, {place}"), |b| {
                b.iter(|| {
                    replace_floor(unread);
                    is_low()
                });
            });
        }
        Err(cause) => println!("read the floor, {place}: not measured, {cause}"),
    }
    replace_context(kept);
}

fn stack(c: &mut Bench) {
    let mut group = c.benchmark_group("stack");
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(500));
    read(&mut group, "main thread");
    std::thread::scope(|scope| {
        scope.spawn(|| read(&mut group, "started thread"));
    });
    assert!(matches!(on_stack(STACK, is_low), Ok(false)));
    group.bench_function("new thread", |b| {
        b.iter(|| on_stack(STACK, is_low).is_ok());
    });
    // A target without the switch of stacks has no such row.
    if on_stack_local(STACK, is_low).is_ok() {
        group.bench_function("mapped stack", |b| {
            b.iter(|| on_stack_local(STACK, is_low).is_ok());
        });
    }
    let rows = on_stack_scoped(STACK, || {
        for walk in [plain, checked, counted] {
            assert_eq!(walk(LEVELS), LEVELS);
        }
        group.bench_function("1000 levels, no check", |b| {
            b.iter(|| plain(black_box(LEVELS)));
        });
        group.bench_function("1000 levels, check", |b| {
            b.iter(|| checked(black_box(LEVELS)));
        });
        group.bench_function("1000 levels, check and count", |b| {
            b.iter(|| counted(black_box(LEVELS)));
        });
    });
    assert!(rows.is_ok());
    group.finish();
}

bench_group!(benches, stack);
bench_main!(benches);
