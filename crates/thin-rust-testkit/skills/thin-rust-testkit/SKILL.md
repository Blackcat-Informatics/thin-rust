---
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: CC-BY-4.0
name: thin-rust-testkit
description: Write property tests, exact snapshots and chunk-boundary checks with thin-rust-testkit instead of proptest, insta or an outside test runner.
---

# Test with thin-rust-testkit

Declare the crate under `[dev-dependencies]` only.

For a parser or decoder that takes its input in parts, compare every
two-part split with the result for the whole input. Start a fresh state
inside the callback. Return a `Result` to check refusals and their offsets
too. The cost is quadratic in the fixture length, so keep fixtures short.

For generated input use `prop_test!`. Use `prop_assert!` and
`prop_assert_eq!` in a property that runs on WebAssembly, because a panic
ends the module before the input is simplified. Turn a reported
counterexample into an ordinary test with `prop::replay`. A property with several
inputs passes its strategies as a tuple, for example
`prop::replay(&(0_u32..1000, 0_u32..1000), "…")`.

For expected text use `assert_inline_snapshot!`. It compares exact bytes,
so line endings and final whitespace count.

```rust
use thin_rust_testkit::assert_inline_snapshot;
use thin_rust_testkit::check_splits;
use thin_rust_testkit::prop::prelude::*;

#[test]
fn a_sum_survives_any_split() {
    let input = b"12345";
    let expected = input.iter().map(|&b| u32::from(b)).sum::<u32>();
    check_splits(input, &expected, |first, second| {
        first.iter().chain(second).map(|&b| u32::from(b)).sum()
    });
}

#[test]
fn exact_text() {
    assert_inline_snapshot!(format!("{}\n", 42), @"42\n");
}

prop_test! {
    #![prop_config(Config::with_cases(64))]

    #[test]
    fn addition_commutes(a in 0_u32..1000, b in 0_u32..1000) {
        prop_assert_eq!(a.checked_add(b), b.checked_add(a));
    }
}
```

Put the tests in `tests/kit.rs` and run `cargo test --locked --test kit`.

`assert_snapshot!("name.txt", text)` reads `tests/snapshots/name.txt` at
run time and needs `**/tests/snapshots/* -text` in the Git attributes.
Install the review command with `cargo install thin-rust-testkit --bin
cargo-thin-snap`, capture candidates with `cargo thin-snap test -- <test command>`
and review them with `cargo thin-snap review`. A target that also runs on
WebAssembly uses `harness = false` and ends in `harness_main!`; the README
states the runner.
