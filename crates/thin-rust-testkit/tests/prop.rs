// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The property harness, checked from outside.
//!
//! * Every generator respects its constraints — range bounds, collection
//!   sizes, over 10 000 samples of each.
//! * Shrinking lands on the exact minimal counterexample of planted failures,
//!   and a shrunk value still satisfies its generator's constraints.
//! * A filter that rejects everything fails with the reject-limit error, and
//!   its neighbour that rejects half its candidates passes.
//! * A passing property runs exactly its configured number of cases.
//! * The printed choice sequence replays the shrunk input.

#![forbid(unsafe_code)]
#![expect(
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::panic,
    reason = "the case bounds the value, and a case fails by a panic"
)]

use std::cell::Cell;
use std::collections::BTreeSet;

use thin_rust_testkit::prop::collection::SizeRange;
use thin_rust_testkit::prop::prelude::*;
use thin_rust_testkit::prop::state_machine::{self, ReferenceStateMachine, SystemUnderTest};
use thin_rust_testkit::prop::{
    Choices, FailedCase, Failure, HexError, Invalid, RunSummary, Runner, parse_cases, parse_seed,
    replay, seed_for,
};

const SAMPLES: usize = 10_000;

fn samples<S: Strategy>(strategy: &S, name: &str, count: usize) -> Vec<S::Value> {
    let mut choices = Choices::random(seed_for(name));
    (0..count)
        .map(|_| strategy.generate(&mut choices).expect("generates"))
        .collect()
}

/// The failure a run must end in, shrunk.
fn failure<S, F>(strategy: &S, name: &str, test: F) -> FailedCase
where
    S: Strategy,
    F: Fn(S::Value) -> Result<(), TestCaseError>,
{
    match Runner::with_seed(Config::default(), name, seed_for(name)).run(strategy, test) {
        Err(Failure::Failed(case)) => *case,
        other => panic!("expected a failed case, got {other:?}"),
    }
}

// ── Generator constraints ──────────────────────────────────────────────────────

fn text_inputs_fit_the_byte_budget_and_hit_multibyte_cases() {
    let runner = Runner::with_seed(Config::with_cases(16), "text", 1);
    let utf8 = prop::text::utf8(4..=9);
    let (_, hits) = runner
        .run_covered(&utf8, 1, |text| {
            prop_assert!((4..=9).contains(&text.len()));
            Ok(!text.is_ascii())
        })
        .expect("exercise non-ASCII paths");
    assert!(hits > 0);
    let missed = runner.run_covered(&prop::text::ascii(5), 1, |text| {
        prop_assert_eq!(text.len(), 5);
        Ok(!text.is_ascii())
    });
    assert_eq!(
        missed,
        Err(prop::CoverageError::Insufficient {
            minimum: 1,
            hits: 0,
            cases: 16
        })
    );

    let parts = prop::text::fragments(&["x", "🙂"], 2..6);
    runner
        .run_text(&parts, |text| {
            prop_assert!((2..6).contains(&text.chars().count()));
            prop_assert!(text.chars().all(|c| matches!(c, 'x' | '🙂')));
            Ok(())
        })
        .expect("each case contains only whole parts");
}

fn borrowed_inputs_shrink_and_replay_as_owned_values() {
    let runner = Runner::with_seed(Config::default(), "borrow", 1);
    let data = prop::collection::bytes(32);
    let check = |bytes: &[u8]| {
        prop_assert!(!bytes.contains(&42));
        Ok(())
    };
    let owned = runner.run(&data, |value| check(&value));
    let borrowed = runner
        .clone()
        .with_retained_draw_bytes(0)
        .run_bytes(&data, check);
    assert_eq!(owned, borrowed);
    let Err(Failure::Failed(case)) = borrowed else {
        panic!("a seeded byte case must contain 42");
    };
    assert_eq!(case.choices_hex, "012a00");
    assert_eq!(replay(&data, &case.choices_hex), [42]);

    let text = prop::text::utf8(0..10);
    let Err(Failure::Failed(case)) = runner.run_text(&text, |s| {
        prop_assert!(s.len() < 3);
        Ok(())
    }) else {
        panic!("a string of at least three bytes fails");
    };
    assert_eq!(replay(&text, &case.choices_hex), "\0\0\0");
}

fn ranges_stay_inside_their_bounds_and_reach_both_ends() {
    let values = samples(&(3u8..9), "ranges_u8", SAMPLES);
    assert!(values.iter().all(|value| (3..9).contains(value)));
    assert_eq!(values.iter().min(), Some(&3));
    assert_eq!(values.iter().max(), Some(&8));

    let values = samples(&(-5i32..=5), "ranges_i32", SAMPLES);
    assert!(values.iter().all(|value| (-5..=5).contains(value)));
    assert_eq!(values.iter().min(), Some(&-5));
    assert_eq!(values.iter().max(), Some(&5));

    let values = samples(&(i64::MIN..=i64::MAX), "ranges_i64_full", 1_000);
    assert!(values.iter().any(|value| *value < 0) && values.iter().any(|value| *value > 0));

    let values = samples(&(2usize..=4), "ranges_usize", SAMPLES);
    assert_eq!(
        values.iter().copied().collect::<BTreeSet<_>>(),
        BTreeSet::from([2, 3, 4])
    );

    let values = samples(&(u64::MAX - 1..=u64::MAX), "ranges_u64_top", 1_000);
    assert!(values.iter().all(|value| *value >= u64::MAX - 1));
}

fn collections_respect_their_size_ranges() {
    let values = samples(
        &prop::collection::vec(any::<u8>(), 2..6),
        "vec_sizes",
        SAMPLES,
    );
    let lengths: BTreeSet<usize> = values.iter().map(Vec::len).collect();
    assert_eq!(lengths, BTreeSet::from([2, 3, 4, 5]));

    let values = samples(&prop::collection::vec(any::<u8>(), 3), "vec_exact", 1_000);
    assert!(values.iter().all(|value| value.len() == 3));

    let values = samples(
        &prop::collection::btree_set(0u8..10, 1..=4),
        "set_sizes",
        SAMPLES,
    );
    assert!(values.iter().all(|set| (1..=4).contains(&set.len())));
    assert_eq!(values.iter().map(BTreeSet::len).max(), Some(4));

    let values = samples(
        &prop::collection::btree_map(0u8..4, any::<bool>(), 0..=4),
        "map_sizes",
        SAMPLES,
    );
    assert!(values.iter().all(|map| map.len() <= 4));
    assert!(values.iter().any(|map| map.len() == 4));

    let values = samples(&prop::option::of(0u8..3), "option", SAMPLES);
    let nones = values.iter().filter(|value| value.is_none()).count();
    assert!(
        (4_000..6_000).contains(&nones),
        "{nones} of {SAMPLES} were None"
    );
    assert!(values.iter().flatten().all(|value| *value < 3));
}

fn selections_unions_and_indexes_draw_only_what_they_offer() {
    let values = samples(
        &prop::sample::select(vec!['x', 'y', 'z']),
        "select",
        SAMPLES,
    );
    assert_eq!(
        values.iter().copied().collect::<BTreeSet<_>>(),
        BTreeSet::from(['x', 'y', 'z'])
    );

    let weighted = prop_oneof![9 => Just(0u16), 1 => Just(1u16)];
    let ones = samples(&weighted, "weighted", SAMPLES)
        .iter()
        .filter(|value| **value == 1)
        .count();
    assert!(
        (700..1_300).contains(&ones),
        "{ones} of {SAMPLES} took the 1-weight arm"
    );

    let indexes = samples(&any::<prop::sample::Index>(), "index", SAMPLES);
    assert!(indexes.iter().all(|index| index.index(7) < 7));
    assert_eq!(
        indexes
            .iter()
            .map(|index| index.index(7))
            .collect::<BTreeSet<_>>()
            .len(),
        7
    );

    let chars = samples(&any::<char>(), "chars", SAMPLES);
    assert!(chars.iter().any(|c| u32::from(*c) > 0xFFFF));
}

fn recursion_respects_its_depth() {
    #[derive(Debug, Clone)]
    enum Tree {
        Leaf,
        Node(Vec<Self>),
    }
    fn depth(tree: &Tree) -> u32 {
        match tree {
            Tree::Leaf => 0,
            Tree::Node(children) => 1 + children.iter().map(depth).max().unwrap_or(0),
        }
    }
    let strategy = Just(Tree::Leaf).prop_recursive(3, 16, 3, |inner| {
        prop::collection::vec(inner, 0..4).prop_map(Tree::Node)
    });
    let trees = samples(&strategy, "recursion", SAMPLES);
    assert!(trees.iter().all(|tree| depth(tree) <= 3));
    assert!(trees.iter().any(|tree| depth(tree) == 3));
    assert!(trees.iter().any(|tree| depth(tree) == 0));
}

fn any_byte_string_drives_a_generator_within_its_constraints() {
    let strategy = (
        prop::collection::vec(10u16..20, 1..5),
        prop::collection::vec(prop::sample::select(vec!['x', 'y', 'z']), 2..=3),
        prop::option::of(any::<bool>()),
    );
    let mut source = Choices::random(seed_for("byte_strings"));
    for _ in 0..2_000 {
        let length = source.draw(64).expect("draws") as usize;
        let bytes: Vec<u8> = (0..length)
            .map(|_| source.draw(255).expect("draws") as u8)
            .collect();
        let (items, text, _) = strategy
            .generate(&mut Choices::from_bytes(&bytes))
            .expect("any bytes generate");
        assert!((1..5).contains(&items.len()) && items.iter().all(|item| (10..20).contains(item)));
        assert!((2..=3).contains(&text.len()) && text.iter().all(|c| ('x'..='z').contains(c)));
    }
    // The empty string is the all-zero sequence: every generator's simplest value.
    assert_eq!(
        strategy.generate(&mut Choices::from_bytes(&[])),
        Ok((vec![10], vec!['x', 'x'], None))
    );
}

// ── Shrinking ──────────────────────────────────────────────────────────────────

fn a_planted_threshold_shrinks_to_exactly_the_threshold() {
    let case = failure(&(0u32..10_000), "threshold", |x| {
        prop_assert!(x < 1000);
        Ok(())
    });
    assert_eq!(case.minimal, "1000");
    assert_eq!(replay(&(0u32..10_000), &case.choices_hex), 1000);
}

fn a_planted_length_bound_shrinks_to_three_minimal_elements() {
    let strategy = prop::collection::vec(0u8..100, 0..20);
    let case = failure(&strategy, "length", |items| {
        prop_assert!(items.len() < 3);
        Ok(())
    });
    assert_eq!(case.minimal, "[0, 0, 0]");
    assert_eq!(replay(&strategy, &case.choices_hex), vec![0, 0, 0]);

    // The minimal elements are the generator's own minimum, not zero.
    let strategy = prop::collection::vec(7u8..100, 0..20);
    let case = failure(&strategy, "length_offset", |items| {
        prop_assert!(items.len() < 3);
        Ok(())
    });
    assert_eq!(case.minimal, "[7, 7, 7]");
}

fn shrunk_values_still_satisfy_their_generators() {
    // Every value fails; the shrink target is each generator's minimum.
    let case = failure(&(1_500u32..10_000), "floor", |_| {
        Err(TestCaseError::fail("always"))
    });
    assert_eq!(case.minimal, "1500");

    let set = prop::collection::btree_set(5u8..50, 2..6);
    let case = failure(&set, "set", |_| Err(TestCaseError::fail("always")));
    let shrunk = replay(&set, &case.choices_hex);
    assert!((2..6).contains(&shrunk.len()) && shrunk.iter().all(|x| (5..50).contains(x)));
    assert_eq!(shrunk, BTreeSet::from([5, 6]));

    // Through a map and a filter: the smallest odd multiple of three above 100.
    let mapped = (0u32..1_000)
        .prop_map(|x| x * 3)
        .prop_filter("odd", |x| x % 2 == 1);
    let case = failure(&mapped, "mapped", |x| {
        prop_assert!(x <= 100);
        Ok(())
    });
    assert_eq!(case.minimal, "105");

    // Through a flat map: a length first, then a vector of exactly that length.
    let dependent = (1usize..8).prop_flat_map(|len| prop::collection::vec(0u8..10, len));
    let case = failure(&dependent, "dependent", |items| {
        prop_assert!(items.iter().map(|&x| u32::from(x)).sum::<u32>() < 12);
        Ok(())
    });
    let shrunk = replay(&dependent, &case.choices_hex);
    assert!((1..8).contains(&shrunk.len()) && shrunk.iter().all(|&x| x < 10));
    assert_eq!(
        shrunk.iter().map(|&x| u32::from(x)).sum::<u32>(),
        12,
        "{shrunk:?}"
    );
    assert_eq!(
        shrunk.len(),
        2,
        "the length drawn up front shrinks too: {shrunk:?}"
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn a_panicking_property_is_shrunk_like_a_returned_failure() {
    let case = failure(&(0i64..=1_000_000), "panics", |x| {
        assert!(x < 4_242, "too big: {x}");
        Ok(())
    });
    assert_eq!(case.minimal, "4242");
    assert!(case.message.contains("too big: 4242"), "{}", case.message);
}

fn the_failure_report_prints_the_input_and_a_replayable_sequence() {
    let strategy = (0u8..=255, prop::collection::vec(b'a'..=b'z', 0..=4));
    let case = failure(&strategy, "report", |(number, text)| {
        prop_assert!(
            number < 200 || text.is_empty(),
            "number {number} text {text:?}"
        );
        Ok(())
    });
    assert_eq!(case.minimal, "(200, [97])");
    assert_eq!(replay(&strategy, &case.choices_hex), (200, vec![97]));
    let report = Failure::Failed(Box::new(case.clone())).to_string();
    for needle in [
        "property `report` failed after",
        "minimal failing input: (200, [97])",
        &format!(
            "choice sequence (hex, for Choices::from_hex): {}",
            case.choices_hex
        ),
        "THIN_RUST_PROP_SEED=0x",
        "number 200 text [97]",
    ] {
        assert!(
            report.contains(needle),
            "{needle:?} missing from:\n{report}"
        );
    }
}

// ── Rejection ──────────────────────────────────────────────────────────────────

fn a_filter_that_rejects_everything_exhausts_the_reject_budget() {
    let strategy = (0u32..100).prop_filter("nothing passes", |_| false);
    let result = Runner::with_seed(Config::default(), "reject_all", 1).run(&strategy, |_| Ok(()));
    match result {
        Err(Failure::TooManyRejects { reason, passed, .. }) => {
            assert_eq!(reason, "nothing passes");
            assert_eq!(passed, 0);
        }
        other => panic!("expected the reject-limit error, got {other:?}"),
    }
}

fn a_filter_that_rejects_half_passes() {
    let strategy = (0u32..100).prop_filter("even only", |x| x % 2 == 0);
    let seen = Cell::new(0u32);
    let summary = Runner::with_seed(Config::default(), "reject_half", 1)
        .run(&strategy, |x| {
            seen.set(seen.get() + 1);
            prop_assert_eq!(x % 2, 0);
            Ok(())
        })
        .expect("a half-rejecting filter passes");
    assert_eq!(summary.cases, 256);
    assert_eq!(seen.get(), 256);
    assert!(
        summary.rejects > 50,
        "about half the candidates were rejected: {summary:?}"
    );
}

fn an_assumption_rejects_the_case_and_the_run_still_reaches_its_count() {
    let seen = Cell::new(0u32);
    let summary = Runner::with_seed(Config::with_cases(40), "assume", 3)
        .run(&(0u32..10), |x| {
            prop_assume!(x != 3);
            seen.set(seen.get() + 1);
            Ok(())
        })
        .expect("passes");
    assert_eq!(seen.get(), 40);
    assert_eq!(summary.cases, 40);
    assert!(summary.rejects > 0);

    let refused =
        Runner::with_seed(Config::with_cases(40), "assume_never", 3).run(&(0u32..10), |_| {
            prop_assume!(false);
            Ok(())
        });
    assert!(
        matches!(refused, Err(Failure::TooManyRejects { .. })),
        "{refused:?}"
    );
}

// ── Case counts and seeds ──────────────────────────────────────────────────────

fn a_passing_property_runs_exactly_its_configured_cases() {
    for cases in [1, 7, 64, 256, 1_000] {
        let seen = Cell::new(0u32);
        let summary = Runner::with_seed(Config::with_cases(cases), "count", 5)
            .run(&any::<u64>(), |_| {
                seen.set(seen.get() + 1);
                Ok(())
            })
            .expect("passes");
        assert_eq!(seen.get(), cases);
        assert_eq!(summary, RunSummary { cases, rejects: 0 });
    }
    assert_eq!(Config::default().cases, 256);
}

#[cfg(not(target_arch = "wasm32"))]
fn zero_case_configuration_cannot_pass_without_exercising_the_property() {
    assert!(
        std::panic::catch_unwind(|| Config::with_cases(0)).is_err(),
        "zero cases must be refused by the convenience constructor"
    );
    let direct = Config {
        cases: 0,
        ..Config::default()
    };
    assert!(
        std::panic::catch_unwind(|| Runner::with_seed(direct, "zero", 1)).is_err(),
        "directly constructed zero-case config must also be refused"
    );
}

fn a_generator_overrun_fails_immediately_without_spending_the_reject_budget() {
    struct Overrun<'a>(&'a Cell<u32>);
    impl Strategy for Overrun<'_> {
        type Value = ();

        fn generate(&self, _: &mut Choices) -> Result<(), Invalid> {
            self.0.set(self.0.get() + 1);
            Err(Invalid::Overrun)
        }
    }

    let generated = Cell::new(0);
    let result =
        Runner::with_seed(Config::default(), "overrun", 7).run(&Overrun(&generated), |()| Ok(()));
    assert!(matches!(
        result,
        Err(Failure::GeneratorOverrun { passed: 0, .. })
    ));
    assert_eq!(generated.get(), 1);
}

thread_local! {
    static MACRO_CASES: Cell<u32> = const { Cell::new(0) };
}

prop_test! {
    #![prop_config(Config::with_cases(37))]

    fn counted_by_the_macro(x in 0u8..10, (a, b) in (any::<bool>(), Just(4u8))) {
        MACRO_CASES.with(|cases| cases.set(cases.get() + 1));
        prop_assert!(x < 10);
        prop_assert_eq!(b, 4);
        let _ = a;
    }
}

fn the_macro_runs_its_configured_cases() {
    MACRO_CASES.with(|cases| cases.set(0));
    counted_by_the_macro();
    assert_eq!(MACRO_CASES.with(Cell::get), 37);
}

prop_test! {
    /// The default configuration: 256 cases.
    fn counted_by_default(_x in any::<u8>()) {
        MACRO_CASES.with(|cases| cases.set(cases.get() + 1));
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fails_above_nine(x in 0u8..=255) {
        prop_assert!(x <= 9, "x was {}", x);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn the_macro_defaults_to_256_cases_and_reports_a_shrunk_failure() {
    MACRO_CASES.with(|cases| cases.set(0));
    counted_by_default();
    assert_eq!(MACRO_CASES.with(Cell::get), 256);

    let payload = std::panic::catch_unwind(fails_above_nine).expect_err("the property fails");
    let message = payload
        .downcast_ref::<String>()
        .expect("the report is a String");
    assert!(
        message.contains("minimal failing input: (10,)"),
        "{message}"
    );
    assert!(message.contains("x was 10"), "{message}");
    // The default seed is the module path and name's, unless the seed variable
    // replaces it for this run.
    let seed = std::env::var(thin_rust_testkit::prop::SEED_VARIABLE).map_or_else(
        |_| seed_for("prop::fails_above_nine"),
        |text| parse_seed(&text).expect("the run's seed variable parses"),
    );
    assert!(message.contains(&format!("{seed:#018x}")), "{message}");
}

fn the_default_seed_is_a_function_of_the_name() {
    assert_eq!(seed_for("a::b"), seed_for("a::b"));
    assert_ne!(seed_for("a::b"), seed_for("a::c"));
    let first = samples(&any::<u64>(), "same", 16);
    assert_eq!(first, samples(&any::<u64>(), "same", 16));
    assert_ne!(first, samples(&any::<u64>(), "other", 16));
}

fn seeds_parse_in_decimal_and_hex_and_refuse_anything_else() {
    assert_eq!(parse_seed("42"), Ok(42));
    assert_eq!(parse_seed("0x2a"), Ok(42));
    assert_eq!(parse_seed(" 0X2A "), Ok(42));
    assert!(parse_seed("forty-two").is_err());
    assert!(parse_seed("0x").is_err());
    assert!(parse_seed("-1").is_err());
}

fn a_signed_seed_is_refused_and_its_unsigned_neighbour_parses() {
    assert_eq!(parse_seed("5"), Ok(5));
    assert!(parse_seed("+5").is_err());
    assert_eq!(parse_seed("0xff"), Ok(0xff));
    assert!(parse_seed("0x+ff").is_err());
    assert!(parse_seed("0x-ff").is_err());
    assert!(parse_seed("-0xff").is_err());
    assert!(parse_seed("+0xff").is_err());
    assert_eq!(parse_seed("18446744073709551615"), Ok(u64::MAX));
    assert!(parse_seed("18446744073709551616").is_err());
}

fn a_case_count_is_positive_decimal_digits_only() {
    assert_eq!(parse_cases("5"), Ok(5));
    assert_eq!(parse_cases(" 12 "), Ok(12));
    assert!(parse_cases("+5").is_err());
    assert!(parse_cases("-5").is_err());
    assert!(parse_cases("0").is_err());
    assert!(parse_cases("0x5").is_err());
    assert!(parse_cases("five").is_err());
}

// ── The rest of the public surface ─────────────────────────────────────────────

fn choices_report_their_mode_and_length() {
    let mut random = Choices::random(1);
    assert!(random.is_random() && random.is_empty());
    assert_eq!(random.len(), 0);
    random.draw(9).expect("draws");
    random.weighted_bool(0.5).expect("draws");
    assert_eq!(random.len(), 2);
    assert!(!random.is_empty());
    let replayed = Choices::from_bytes(&random.to_bytes());
    assert!(!replayed.is_random() && replayed.is_empty());
    assert_eq!(random.to_hex().len(), 4, "two one-byte draws");

    let error: HexError = Choices::from_hex("abc").expect_err("odd length");
    assert!(error.to_string().contains("even number"), "{error}");
    Choices::from_hex("abcd").expect("the valid neighbour decodes");
}

fn an_exhausted_budget_and_a_runaway_generator_are_invalid() {
    let mut choices = Choices::from_bytes(&[]);
    let never = (0u8..10).prop_filter("never", |_| false);
    assert_eq!(never.generate(&mut choices), Err(Invalid::RejectLimit));
    assert!(Invalid::RejectLimit.to_string().contains("reject budget"));
    assert!(
        Invalid::Overrun
            .to_string()
            .contains(&Choices::MAX_DRAWS.to_string())
    );

    let weights = [0, 3, 0];
    let mut random = Choices::random(4);
    for _ in 0..200 {
        assert_eq!(
            random.weighted_index(&weights),
            Ok(1),
            "zero weights are never drawn"
        );
    }
    let mut empty = Choices::from_bytes(&[]);
    assert_eq!(empty.weighted_index(&weights), Ok(1));
    let mut replay = Choices::from_hex("00").expect("zero ticket");
    assert_eq!(replay.weighted_index(&weights), Ok(1));
    let mut last = Choices::from_hex("02").expect("last ticket");
    assert_eq!(last.weighted_index(&weights), Ok(1));
}

fn shrinking_a_weighted_union_cannot_enter_a_zero_weight_arm() {
    let weighted = prop_oneof![0 => Just(0u8), 3 => Just(1u8), 0 => Just(2u8)];
    let failed = failure(&weighted, "zero_weight_shrink", |_| {
        Err(TestCaseError::fail("planted failure"))
    });
    assert_eq!(failed.minimal, "1");
    assert_eq!(replay(&weighted, &failed.choices_hex), 1);
}

fn size_ranges_convert_from_every_range_form() {
    let exact = SizeRange::from(3);
    assert_eq!((exact.min(), exact.max()), (3, 3));
    let half_open = SizeRange::from(2..5);
    assert_eq!((half_open.min(), half_open.max()), (2, 4));
    assert!(half_open.contains(2) && half_open.contains(4) && !half_open.contains(5));
    assert_eq!(SizeRange::from(1..=6), SizeRange::new(1, 6));
    assert_eq!(SizeRange::from(..4), SizeRange::new(0, 3));
    assert_eq!(SizeRange::from(..=4), SizeRange::new(0, 4));
    assert_eq!(SizeRange::new(1, 6).to_string(), "1..=6");
    #[cfg(not(target_arch = "wasm32"))]
    assert!(
        std::panic::catch_unwind(|| SizeRange::from(3..3)).is_err(),
        "an empty range"
    );
}

fn weighted_options_and_booleans_follow_their_probabilities() {
    let options = samples(
        &prop::option::weighted(0.9, Just(1u8)),
        "weighted_option",
        SAMPLES,
    );
    let somes = options.iter().filter(|value| value.is_some()).count();
    assert!(
        (8_500..9_500).contains(&somes),
        "{somes} of {SAMPLES} were Some"
    );
    let flags = samples(&prop::bool::weighted(0.1), "weighted_bool", SAMPLES);
    let trues = flags.iter().filter(|flag| **flag).count();
    assert!(
        (500..1_500).contains(&trues),
        "{trues} of {SAMPLES} were true"
    );
    let fair = samples(&prop::bool::ANY, "fair_bool", SAMPLES);
    let trues = fair.iter().filter(|flag| **flag).count();
    assert!(
        (4_500..5_500).contains(&trues),
        "{trues} of {SAMPLES} were true"
    );
    #[cfg(not(target_arch = "wasm32"))]
    assert!(std::panic::catch_unwind(|| prop::bool::weighted(1.5)).is_err());
}

fn an_index_resolves_against_the_collection_it_meets() {
    let index = replay(&any::<prop::sample::Index>(), "8000000000000000");
    assert_eq!(index.index(10), 5, "one half of the way along");
    assert_eq!(*index.get(&['a', 'b', 'c', 'd']), 'c');
    assert_eq!(replay(&any::<prop::sample::Index>(), "").index(3), 0);
}

fn signed_integers_reach_both_ends_and_shrink_to_zero() {
    let signed = samples(&any::<i8>(), "signed", SAMPLES);
    assert!(signed.contains(&i8::MIN) && signed.contains(&i8::MAX));
    assert_eq!(
        replay(&any::<i64>(), ""),
        0,
        "a signed integer shrinks to zero"
    );
    assert_eq!(replay(&any::<i64>(), "0000000000000001"), -1);
    assert_eq!(replay(&any::<i64>(), "0000000000000002"), 1);
    assert_eq!(replay(&any::<char>(), ""), '\0');
}

// ── Stateful testing ───────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum Op {
    Push(u8),
    Pop,
    Clear,
}

#[derive(Debug)]
struct StackModel;

impl ReferenceStateMachine for StackModel {
    type State = Vec<u8>;
    type Transition = Op;

    fn init_state(&self) -> BoxedStrategy<Vec<u8>> {
        Just(Vec::new()).boxed()
    }

    fn transitions(&self, _state: &Vec<u8>) -> BoxedStrategy<Op> {
        prop_oneof![
            any::<u8>().prop_map(Op::Push),
            Just(Op::Pop),
            Just(Op::Clear),
        ]
        .boxed()
    }

    fn preconditions(&self, state: &Vec<u8>, op: &Op) -> bool {
        !matches!(op, Op::Pop) || !state.is_empty()
    }

    fn apply(&self, mut state: Vec<u8>, op: &Op) -> Vec<u8> {
        match op {
            Op::Push(value) => state.push(*value),
            Op::Pop => {
                state.pop();
            }
            Op::Clear => state.clear(),
        }
        state
    }
}

/// A stack with a planted defect: pushing a value of 100 or more while it
/// already holds two values drops the push.
struct BuggyStack(Vec<u8>);

impl SystemUnderTest<StackModel> for BuggyStack {
    fn init(state: &Vec<u8>) -> Self {
        Self(state.clone())
    }

    fn apply(&mut self, op: &Op, _after: &Vec<u8>) -> Result<(), TestCaseError> {
        match op {
            Op::Push(value) if *value >= 100 && self.0.len() >= 2 => {}
            Op::Push(value) => self.0.push(*value),
            Op::Pop => {
                prop_assert!(self.0.pop().is_some(), "popped an empty stack");
            }
            Op::Clear => self.0.clear(),
        }
        Ok(())
    }

    fn check_invariants(&self, state: &Vec<u8>) -> Result<(), TestCaseError> {
        prop_assert_eq!(&self.0, state);
        Ok(())
    }
}

/// The same stack without the defect.
struct GoodStack(Vec<u8>);

impl SystemUnderTest<StackModel> for GoodStack {
    fn init(state: &Vec<u8>) -> Self {
        Self(state.clone())
    }

    fn apply(&mut self, op: &Op, _after: &Vec<u8>) -> Result<(), TestCaseError> {
        match op {
            Op::Push(value) => self.0.push(*value),
            Op::Pop => {
                prop_assert!(self.0.pop().is_some(), "popped an empty stack");
            }
            Op::Clear => self.0.clear(),
        }
        Ok(())
    }

    fn check_invariants(&self, state: &Vec<u8>) -> Result<(), TestCaseError> {
        prop_assert_eq!(&self.0, state);
        Ok(())
    }
}

fn a_state_machine_failure_shrinks_to_the_shortest_failing_run() {
    let strategy = state_machine::sequences(StackModel, 0..40);
    let case = failure(&strategy, "stack", |run| run.execute::<BuggyStack>());
    let shrunk = replay(&strategy, &case.choices_hex);
    assert_eq!(
        format!("{:?}", shrunk.transitions),
        "[Push(0), Push(0), Push(100)]",
        "{case:?}"
    );
    assert!(
        case.message.starts_with("at step 2 (Push(100))"),
        "{}",
        case.message
    );
}

fn a_correct_system_passes_its_state_machine() {
    let strategy = state_machine::sequences(StackModel, 0..40);
    let seen = Cell::new(0u32);
    Runner::with_seed(Config::default(), "good_stack", 9)
        .run(&strategy, |run| {
            seen.set(seen.get() + 1);
            run.execute::<GoodStack>()
        })
        .expect("the correct stack matches its model");
    assert_eq!(seen.get(), 256);
    // Preconditions hold in every generated run: no pop from an empty model.
    for run in samples(&strategy, "stack_preconditions", 1_000) {
        let mut depth = 0usize;
        for op in &run.transitions {
            match op {
                Op::Push(_) => depth += 1,
                Op::Pop => {
                    assert!(depth > 0, "{run:?}");
                    depth -= 1;
                }
                Op::Clear => depth = 0,
            }
        }
    }
}

thin_rust_testkit::harness_main!(
    text_inputs_fit_the_byte_budget_and_hit_multibyte_cases,
    borrowed_inputs_shrink_and_replay_as_owned_values,
    ranges_stay_inside_their_bounds_and_reach_both_ends,
    collections_respect_their_size_ranges,
    selections_unions_and_indexes_draw_only_what_they_offer,
    recursion_respects_its_depth,
    any_byte_string_drives_a_generator_within_its_constraints,
    a_planted_threshold_shrinks_to_exactly_the_threshold,
    a_planted_length_bound_shrinks_to_three_minimal_elements,
    shrunk_values_still_satisfy_their_generators,
    #[cfg(not(target_arch = "wasm32"))]
    a_panicking_property_is_shrunk_like_a_returned_failure,
    the_failure_report_prints_the_input_and_a_replayable_sequence,
    a_filter_that_rejects_everything_exhausts_the_reject_budget,
    a_filter_that_rejects_half_passes,
    an_assumption_rejects_the_case_and_the_run_still_reaches_its_count,
    a_passing_property_runs_exactly_its_configured_cases,
    #[cfg(not(target_arch = "wasm32"))]
    zero_case_configuration_cannot_pass_without_exercising_the_property,
    a_generator_overrun_fails_immediately_without_spending_the_reject_budget,
    the_macro_runs_its_configured_cases,
    #[cfg(not(target_arch = "wasm32"))]
    the_macro_defaults_to_256_cases_and_reports_a_shrunk_failure,
    the_default_seed_is_a_function_of_the_name,
    seeds_parse_in_decimal_and_hex_and_refuse_anything_else,
    a_signed_seed_is_refused_and_its_unsigned_neighbour_parses,
    a_case_count_is_positive_decimal_digits_only,
    choices_report_their_mode_and_length,
    an_exhausted_budget_and_a_runaway_generator_are_invalid,
    shrinking_a_weighted_union_cannot_enter_a_zero_weight_arm,
    size_ranges_convert_from_every_range_form,
    weighted_options_and_booleans_follow_their_probabilities,
    an_index_resolves_against_the_collection_it_meets,
    signed_integers_reach_both_ends_and_shrink_to_zero,
    a_state_machine_failure_shrinks_to_the_shortest_failing_run,
    a_correct_system_passes_its_state_machine,
);
