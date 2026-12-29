// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Run every operation on both forms of a pool and outside every pool, and require the
//! results of a plain loop. The same program runs natively and in WebAssembly.

#![forbid(unsafe_code)]

use std::error::Error;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicUsize, Ordering};

use thin_rust_par as par;

/// Every operation against its single-threaded result.
fn check(items: &[u32]) {
    let doubled: Vec<u64> = items.iter().map(|&x| u64::from(x) * 2).collect();
    assert_eq!(par::map(items, |&x| u64::from(x) * 2), doubled);
    assert_eq!(
        par::map_init(items, || 2, |two, &x| u64::from(x) * *two),
        doubled
    );
    let sums: Vec<u64> = doubled.chunks(3).map(|chunk| chunk.iter().sum()).collect();
    let sum = |chunk: &[u32]| chunk.iter().map(|&x| u64::from(x) * 2).sum::<u64>();
    assert_eq!(par::map_chunks(items, 3, |_, chunk| sum(chunk)), sums);
    assert_eq!(
        par::try_map_chunks(items, 3, |_, chunk| sum(chunk)).as_ref(),
        Ok(&sums)
    );

    let mut own = items.to_vec();
    let previous = par::map_mut(&mut own, |x| std::mem::replace(x, *x / 2));
    assert_eq!(previous, items);
    assert!(own.iter().zip(items).all(|(half, x)| *half == x / 2));

    let mut ordered = items.to_vec();
    ordered.sort_unstable();
    own.copy_from_slice(items);
    par::sort_unstable_by(&mut own, Ord::cmp);
    assert_eq!(own, ordered);

    let seen = AtomicUsize::new(0);
    par::for_each(items, |_| {
        seen.fetch_add(1, Ordering::Relaxed);
    });
    par::for_each_until(items, |_, _| {
        seen.fetch_add(1, Ordering::Relaxed);
        ControlFlow::Continue(())
    });
    assert_eq!(seen.load(Ordering::Relaxed), 2 * items.len());
    assert_eq!(
        par::join(|| items.len(), || items.first()),
        (items.len(), items.first())
    );
}

fn main() -> Result<(), Box<dyn Error>> {
    let items: Vec<u32> = (0..500_u32).map(|x| x * 7919 % 10_007).collect();
    let pools = [par::Pool::new(3)?, par::Pool::builder(3).scoped().build()?];
    // Empty, one item, and more items than workers.
    for input in [&items[..0], &items[..1], &items] {
        check(input);
        for pool in &pools {
            pool.install(|| check(input))?;
        }
    }
    for pool in &pools {
        let indexes = pool.broadcast(|index| index)?;
        assert_eq!(indexes.len(), pool.threads());
        assert!(indexes.into_iter().eq(0..pool.threads()));
        // A broadcast needs every worker, and the caller of a plan waits for one.
        let refused = pool.install(|| par::map(&[(), ()], |()| par::broadcast(|_| ()).is_err()))?;
        assert_eq!(refused, [true, true]);
    }
    assert!(matches!(
        par::Pool::new(0),
        Err(par::PoolError::ZeroThreads)
    ));
    if cfg!(target_family = "wasm") {
        assert!(pools.iter().all(|pool| pool.threads() == 1));
    }
    Ok(())
}
