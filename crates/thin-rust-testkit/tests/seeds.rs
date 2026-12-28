// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A fixed seed gives the same cases, the same shrunk failures and the same
//! streams in every version and on every target.
//!
//! `PINNED` is what this program printed when it was built with the test
//! support crate that this one was moved from. A change to it breaks every
//! stored choice sequence and every fixture that is made from a seed.

#![forbid(unsafe_code)]
#![expect(clippy::expect_used, clippy::panic, reason = "a case fails by a panic")]

use std::fmt::{Debug, Write as _};

use thin_rust_testkit::bench::stats;
use thin_rust_testkit::prop::prelude::*;
use thin_rust_testkit::prop::state_machine::{self, ReferenceStateMachine, SystemUnderTest};
use thin_rust_testkit::prop::{Choices, Failure, Runner, seed_for};
use thin_rust_testkit::rng::{Xoshiro256, permute};

/// The first five values that `strategy` draws from the seed of `name`.
fn values<S: Strategy>(out: &mut String, name: &str, strategy: &S)
where
    S::Value: Debug,
{
    let mut choices = Choices::random(seed_for(name));
    let drawn: Vec<S::Value> = (0..5)
        .map(|_| strategy.generate(&mut choices).expect("a value"))
        .collect();
    writeln!(out, "{name}: {drawn:?} from {}", choices.to_hex()).expect("a string");
}

/// Everything that the failure of `test` reports, after shrinking.
fn failure<S: Strategy>(
    out: &mut String,
    name: &str,
    strategy: &S,
    test: impl Fn(S::Value) -> Result<(), TestCaseError>,
) {
    let runner = Runner::with_seed(Config::default(), name, seed_for(name));
    match runner.run(strategy, test) {
        Err(Failure::Failed(case)) => writeln!(
            out,
            "{name}: seed {:#x}, {} passed, {} shrinks to {} from {}: {}",
            case.seed, case.passed, case.shrinks, case.minimal, case.choices_hex, case.message
        )
        .expect("a string"),
        other => panic!("{name}: expected a failed case, got {other:?}"),
    }
}

/// One step of a counter.
#[derive(Clone, Debug)]
enum Step {
    Add(u8),
    Clear,
}

#[derive(Debug)]
struct CounterModel;

impl ReferenceStateMachine for CounterModel {
    type State = u32;
    type Transition = Step;

    fn init_state(&self) -> BoxedStrategy<u32> {
        (0u32..5).boxed()
    }

    fn transitions(&self, _: &u32) -> BoxedStrategy<Step> {
        prop_oneof![4 => any::<u8>().prop_map(Step::Add), 1 => Just(Step::Clear)].boxed()
    }

    fn preconditions(&self, state: &u32, step: &Step) -> bool {
        *state > 0 || !matches!(step, Step::Clear)
    }

    fn apply(&self, state: u32, step: &Step) -> u32 {
        match step {
            Step::Add(amount) => state + u32::from(*amount),
            Step::Clear => 0,
        }
    }
}

/// A counter that goes wrong above 300.
struct Saturating(u32);

impl SystemUnderTest<CounterModel> for Saturating {
    fn init(state: &u32) -> Self {
        Self(*state)
    }

    fn apply(&mut self, step: &Step, after: &u32) -> Result<(), TestCaseError> {
        self.0 = match step {
            Step::Add(amount) => (self.0 + u32::from(*amount)).min(300),
            Step::Clear => 0,
        };
        prop_assert_eq!(self.0, *after);
        Ok(())
    }
}

/// The values, the failures and the streams of fixed seeds, one on each line.
fn transcript() -> String {
    let mut out = String::new();
    values(
        &mut out,
        "integers",
        &(3u8..9, -5i32..=5, any::<i64>(), any::<u16>()),
    );
    values(
        &mut out,
        "text",
        &prop::collection::vec(any::<char>(), 0..4),
    );
    values(
        &mut out,
        "sets",
        &prop::collection::btree_set(0u8..40, 1..=4),
    );
    values(
        &mut out,
        "maps",
        &prop::collection::btree_map(0u8..9, any::<bool>(), 0..3),
    );
    values(&mut out, "options", &prop::option::of(0u8..200));
    values(
        &mut out,
        "weights",
        &prop_oneof![3 => 0u8..10, 1 => 90u8..99],
    );
    values(
        &mut out,
        "selected",
        &prop::sample::select(vec!["a", "b", "c"]),
    );
    let odd = (0u32..1_000).prop_filter("odd", |x| x % 2 == 1);
    values(&mut out, "filtered", &odd);
    let sized = (1usize..5).prop_flat_map(|len| prop::collection::vec(0u8..10, len));
    values(&mut out, "dependent", &sized);

    let list = prop::collection::vec(0u16..1_000, 0..20);
    failure(&mut out, "threshold", &(0u32..10_000), |x| {
        prop_assert!(x < 1_000, "{} is large", x);
        Ok(())
    });
    failure(&mut out, "sum", &list, |items| {
        let sum: u32 = items.iter().copied().map(u32::from).sum();
        prop_assert!(sum < 2_345, "the sum is {}", sum);
        Ok(())
    });
    failure(&mut out, "order", &list, |items| {
        prop_assert!(items.is_sorted());
        Ok(())
    });
    failure(&mut out, "length_first", &sized, |items| {
        prop_assert!(items.iter().copied().map(u32::from).sum::<u32>() < 12);
        Ok(())
    });
    let runs = state_machine::sequences(CounterModel, 0..20);
    failure(&mut out, "machine", &runs, |run| {
        run.execute::<Saturating>()
    });

    let mut stream = Xoshiro256::from_seed(seed_for("stream"));
    let words = [(); 4].map(|()| stream.next_u64());
    writeln!(out, "stream: {words:x?}").expect("a string");
    writeln!(out, "bounded: {:?}", [(); 8].map(|()| stream.up_to(99))).expect("a string");
    writeln!(
        out,
        "permuted: {:?}",
        permute(&[0, 1, 2, 3, 4, 5, 6, 7], 35)
    )
    .expect("a string");
    let samples: Vec<f64> = (0..20).map(|_| stream.unit()).collect();
    let interval = stats::bootstrap_median(&samples, 200, 0.95, seed_for("interval"));
    writeln!(out, "interval: {interval:?}").expect("a string");
    out
}

const PINNED: &str = r#"integers: [(5, 3, -8773746957841584695, 11772), (7, 3, -5218893491710181620, 60915), (7, 5, -2574456908357169060, 43030), (6, 4, -6522602307954846629, 6722), (8, 5, 6761149776876445558, 59295)] from 0208f38538bee69fa46d2dfc040890da77f5abf781e7edf3040a47749dd6105bdf47a8160309b509e07b519557491a42050abba8dbccc7dd3eece79f
text: [['\u{69cf5}', '\u{5ff88}', '\u{9626a}'], ['\u{e51a2}', '\u{80f5b}'], ['\u{39877}', '\u{6a110}'], [], []] from 010694f50105f78801095a6a010e49a20108075b000103907701069910000000
sets: [{4}, {27}, {9, 20, 33, 37}, {1, 11, 17, 33}, {1, 10, 14}] from 04001b00140109012501211101210101010b0a0101010e00
maps: [{5: true}, {3: false}, {1: true, 5: true}, {3: true}, {1: false}] from 01050100010300000101010105010103010001010000
options: [Some(167), None, None, Some(46), None] from 01a70000012e00
weights: [2, 94, 1, 7, 7] from 00020304000100070007
selected: ["a", "c", "a", "a", "b"] from 0002000001
filtered: [791, 277, 441, 29, 419] from 016803360317011501b9000c001a01ec001d01a3
dependent: [[9, 5, 4], [0, 4, 7], [0, 4], [4, 6], [1, 6, 8, 7]] from 02090504020004070100040104060301060807
threshold: seed 0x9a3b97cc9e82f860, 1 passed, 7 shrinks to 1000 from 03e8: 1000 is large
sum: seed 0xb00fd8f3dfbd5141, 0 passed, 20 shrinks to [347, 999, 999] from 01015b0103e70103e700: the sum is 2345
order: seed 0xa771d9d78ba0bead, 0 passed, 8 shrinks to [1, 0] from 01000101000000: assertion failed: items.is_sorted()
length_first: seed 0xe67fef5fd0fc4bdf, 5 passed, 5 shrinks to [3, 9] from 010309: assertion failed: items.iter().copied().map(u32::from).sum::<u32>() < 12
machine: seed 0x18231745dd3c0fee, 0 passed, 20 shrinks to Sequence { initial: 0, transitions: [Add(46), Add(255)], .. } from 0001002e0100ff00: at step 1 (Add(255)): assertion failed: `(left == right)`
  left: `300`,
 right: `301`
stream: [215f55e12022e62, c0e7c2d3f039ab04, b335dde64e1f4671, c1f9580b18d95614]
bounded: [24, 68, 23, 87, 21, 79, 76, 58]
permuted: [6, 5, 4, 7, 1, 0, 3, 2]
interval: Interval { low: 0.27585980534110915, high: 0.8365778525123007 }
"#;

fn a_fixed_seed_gives_the_pinned_cases_and_failures() {
    let observed = transcript();
    for (observed, pinned) in observed.lines().zip(PINNED.lines()) {
        assert_eq!(observed, pinned);
    }
    assert_eq!(observed.lines().count(), PINNED.lines().count());
}

fn text_cases_keep_their_draw_sequence() {
    let mut out = String::new();
    values(&mut out, "utf8", &prop::text::utf8(0..5));
    values(&mut out, "ascii", &prop::text::ascii(0..5));
    values(&mut out, "parts", &prop::text::fragments(&["a", "é"], 0..4));
    assert_eq!(
        out,
        r#"utf8: ["߿", "TdW", "\u{1e}\0", "i", ">\u{80}0"] from 020208030054030064035702001e020001006904013e02070030
ascii: ["I", "\u{1e}\u{1}", "}#K", "\u{18}6|", "nA"] from 0149021e01037d234b0318367c026e41
parts: ["", "a", "", "a", "éé"] from 00010000000100000101010100
"#
    );
}

thin_rust_testkit::harness_main!(
    a_fixed_seed_gives_the_pinned_cases_and_failures,
    text_cases_keep_their_draw_sequence
);
