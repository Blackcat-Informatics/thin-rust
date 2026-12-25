// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The fixture for the `wasm32` runner's host seal.
//!
//! `tools/testkit.py` runs it on `wasm32` one case at a time
//! (`--exact <name>`). The cases whose names end in `_fails` read a host clock
//! or entropy source inside [`without_host_clock_or_entropy`]. Each must fail
//! its run, and the error must name the source. The cases whose names end in
//! `_passes` make the same read outside the seal, or after it, and must pass.
//! One more case checks what the report says about a property that panics.
//! Natively there is no host seal. Only the case that checks the seal hands
//! back its computation's value is registered there.

#![forbid(unsafe_code)]
#![cfg_attr(
    target_arch = "wasm32",
    expect(clippy::panic, reason = "a case fails by a panic")
)]

use thin_rust_testkit::harness::without_host_clock_or_entropy;
#[cfg(target_arch = "wasm32")]
use thin_rust_testkit::probe;

/// The seal is transparent to a computation that reads no host source.
fn the_seal_returns_the_computations_value_passes() {
    assert_eq!(without_host_clock_or_entropy(|| 6 * 7), 42);
}

#[cfg(target_arch = "wasm32")]
fn a_host_clock_read_outside_the_seal_passes() {
    assert!(probe::date_now() > 0.0, "Date.now works outside the seal");
}

#[cfg(target_arch = "wasm32")]
fn a_host_clock_read_inside_the_seal_fails() {
    let now = without_host_clock_or_entropy(probe::date_now);
    panic!("the sealed Date.now gave {now}");
}

#[cfg(target_arch = "wasm32")]
fn a_host_entropy_read_outside_the_seal_passes() {
    let value = probe::math_random();
    assert!((0.0..1.0).contains(&value), "Math.random gave {value}");
}

#[cfg(target_arch = "wasm32")]
fn a_host_entropy_read_inside_the_seal_fails() {
    let value = without_host_clock_or_entropy(probe::math_random);
    panic!("the sealed Math.random gave {value}");
}

/// Leaving the seal gives the clock back.
#[cfg(target_arch = "wasm32")]
fn a_host_clock_read_after_the_seal_passes() {
    without_host_clock_or_entropy(|| ());
    assert!(probe::date_now() > 0.0, "Date.now works after the seal");
}

/// Leaving an inner seal does not lift the outer one.
#[cfg(target_arch = "wasm32")]
fn a_host_clock_read_after_a_nested_seal_fails() {
    let now = without_host_clock_or_entropy(|| {
        without_host_clock_or_entropy(|| ());
        probe::date_now()
    });
    panic!("Date.now gave {now} inside the outer seal");
}

/// A panic inside a property ends the module, so the report of the harness
/// carries the seed and the choice sequence.
#[cfg(target_arch = "wasm32")]
fn a_property_that_panics_names_its_seed_fails() {
    use thin_rust_testkit::prop::{Config, Runner};

    let outcome = Runner::with_seed(Config::default(), "panics_above_nine", 7).run(
        &(0_u32..1000),
        |number| {
            assert!(number < 10, "the number was {number}");
            Ok(())
        },
    );
    panic!("the run went on with {outcome:?}");
}

thin_rust_testkit::harness_main!(
    the_seal_returns_the_computations_value_passes,
    #[cfg(target_arch = "wasm32")]
    a_host_clock_read_outside_the_seal_passes,
    #[cfg(target_arch = "wasm32")]
    a_host_clock_read_inside_the_seal_fails,
    #[cfg(target_arch = "wasm32")]
    a_host_entropy_read_outside_the_seal_passes,
    #[cfg(target_arch = "wasm32")]
    a_host_entropy_read_inside_the_seal_fails,
    #[cfg(target_arch = "wasm32")]
    a_host_clock_read_after_the_seal_passes,
    #[cfg(target_arch = "wasm32")]
    a_host_clock_read_after_a_nested_seal_fails,
    #[cfg(target_arch = "wasm32")]
    a_property_that_panics_names_its_seed_fails,
);
