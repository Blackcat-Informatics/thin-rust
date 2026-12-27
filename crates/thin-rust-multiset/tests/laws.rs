// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The laws of the sum, its refusals, and what separates the two values.

#![forbid(unsafe_code)]

use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};
use thin_rust_frame::Domain;
use thin_rust_multiset::{
    Multiset256, MultisetError, SortedError, sorted_preimage_with, try_sorted_preimage_with,
    try_sorted_slice_with,
};

const ROWS: Domain = Domain::new(b"example/rows/v1");

/// The sum of members whose limbs carry into each other.
fn total(members: &[[u8; 32]]) -> Multiset256 {
    let mut set = Multiset256::default();
    for &member in members {
        assert_eq!(set.insert(member), Ok(()));
    }
    set
}

fn identity(members: &[[u8; 32]]) -> Vec<u8> {
    let mut members = members.to_vec();
    members.sort_unstable();
    let mut bytes = Vec::new();
    sorted_preimage_with(ROWS, members, &mut |part| bytes.extend_from_slice(part));
    bytes
}

/// Every order of four members, two of them equal, gives one sum and one
/// sorted preimage.
#[test]
fn the_order_of_the_members_does_not_count() {
    let members = [[0xff; 32], [0x80; 32], [0x01; 32], [0x80; 32]];
    let (sum, bytes) = (total(&members), identity(&members));
    let mut orders = 0;
    for code in 0..256_usize {
        let places = [code & 3, code >> 2 & 3, code >> 4 & 3, code >> 6];
        if places.iter().fold(0, |seen, place| seen | 1 << place) != 0b1111 {
            continue;
        }
        let order = places.map(|place| members[place]);
        assert_eq!(total(&order), sum);
        assert_eq!(identity(&order), bytes);
        orders += 1;
    }
    assert_eq!(orders, 24);
}

#[test]
fn a_carry_and_a_borrow_run_through_all_256_bits() {
    let mut one = [0; 32];
    one[0] = 1;
    let mut value = Multiset256::from_parts([u8::MAX; 32], 1);
    value.insert(one).expect("two members");
    assert_eq!(value, Multiset256::from_parts([0; 32], 2));
    value.remove(one).expect("one member stays");
    assert_eq!(value, Multiset256::from_parts([u8::MAX; 32], 1));
}

#[test]
fn a_refused_change_leaves_the_value_as_it_was() {
    let before = Multiset256::from_parts([7; 32], u128::MAX);
    let mut full = before;
    assert_eq!(
        full.insert([1; 32]),
        Err(MultisetError::Overflow {
            before: u128::MAX,
            added: 1
        })
    );
    assert_eq!(full, before);

    let before = Multiset256::from_parts([7; 32], 2);
    let mut few = before;
    let more = Multiset256::from_parts([3; 32], 3);
    assert_eq!(
        few.subtract(more),
        Err(MultisetError::Underflow {
            before: 2,
            removed: 3
        })
    );
    assert_eq!(few, before);
}

#[test]
fn parts_combine_and_leave_with_their_repeated_members() {
    let twice = total(&[[17; 32], [17; 32]]);
    let once = total(&[[23; 32]]);
    let (mut left, mut right) = (twice, once);
    left.combine(once).expect("three members");
    right.combine(twice).expect("three members");
    assert_eq!(left, right);
    assert_eq!(left, total(&[[17; 32], [23; 32], [17; 32]]));
    left.subtract(once).expect("two members stay");
    assert_eq!(left, twice);
    left.subtract(twice).expect("none stays");
    assert_eq!(left, Multiset256::default());
}

/// A party that chooses the members makes two multisets with one sum and one
/// population. The sorted preimage tells them apart, as it does a member and
/// its repetition.
#[test]
fn the_sorted_preimage_separates_multisets_with_one_sum() {
    let (a, b, c) = ([5; 32], [200; 32], [90; 32]);
    let mut rest = total(&[a, b]);
    rest.remove(c).expect("one member stays");
    let d = *rest.sum();
    assert_eq!(total(&[a, b]), total(&[c, d]));
    assert_ne!(identity(&[a, b]), identity(&[c, d]));
    assert_ne!(identity(&[a]), identity(&[a, a]));
}

/// Without the refusal, a caller that forgets to sort gets one value for each
/// order.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "ascending order")]
fn a_debug_build_refuses_members_out_of_order() {
    sorted_preimage_with(ROWS, [[2; 32], [1; 32]], &mut |_| {});
}

#[test]
fn slice_updates_propagate_carries_and_check_the_whole_population_first() {
    let mut one = [0; 32];
    one[0] = 1;
    let members = [[0xff; 32], one, one, [0; 32]];
    let mut sum = Multiset256::default();
    for n in 0..=members.len() {
        let part = &members[..n];
        sum.insert_slice(part).expect("the slice fits");
        assert_eq!(sum, total(part));
        sum.remove_slice(part).expect("all members are present");
        assert_eq!(sum, Multiset256::default());
    }
    let before = Multiset256::from_parts(one, u128::MAX - 3);
    let mut full = before;
    assert_eq!(
        full.insert_slice(&members),
        Err(MultisetError::Overflow {
            before: u128::MAX - 3,
            added: 4,
        })
    );
    assert_eq!(full, before);
    let before = Multiset256::from_parts(one, 3);
    let mut few = before;
    assert_eq!(
        few.remove_slice(&members),
        Err(MultisetError::Underflow {
            before: 3,
            removed: 4,
        })
    );
    assert_eq!(few, before);

    // A stored partial sum can have a zero count and nonzero bytes.
    let partial = Multiset256::from_parts(one, 0);
    sum.combine(partial).expect("zero population change");
    assert_eq!(sum, partial);
    sum.subtract(partial).expect("zero population change");
    assert_eq!(sum, Multiset256::default());
}

#[test]
fn checked_order_controls_which_prefix_reaches_the_sink() {
    let members = [[1; 32], [2; 32], [2; 32], [0; 32], [1; 32]];
    for n in 0..=3 {
        let prefix = &members[..n];
        let expected = identity(prefix);
        let mut bytes = Vec::new();
        try_sorted_slice_with(ROWS, prefix, |part| {
            bytes.extend_from_slice(part);
            Ok::<_, ()>(())
        })
        .expect("ordered");
        assert_eq!(bytes, expected);
        bytes.clear();
        try_sorted_preimage_with(ROWS, prefix, |part| {
            bytes.extend_from_slice(part);
            Ok::<_, ()>(())
        })
        .expect("ordered");
        assert_eq!(bytes, expected);
    }
    let error = Err(SortedError::Descending { index: 3 });
    let mut bytes = Vec::new();
    let mut write = |part: &[u8]| {
        bytes.extend_from_slice(part);
        Ok::<_, ()>(())
    };
    assert_eq!(try_sorted_slice_with(ROWS, &members, &mut write), error);
    assert_eq!(try_sorted_preimage_with(ROWS, &members, write), error);
    let complete = identity(&members[..3]);
    assert_eq!(bytes, complete[..complete.len() - 16]);

    let mut calls = 0;
    let result = try_sorted_preimage_with(ROWS, &members, |_| {
        calls += 1;
        if calls == 4 { Err("closed") } else { Ok(()) }
    });
    assert_eq!(result, Err(SortedError::Sink("closed")));
    assert_eq!(calls, 4);
}

/// The code and the integer fields of one refusal, in order.
#[derive(Default)]
struct Fields {
    code: &'static str,
    seen: Vec<(&'static str, u128)>,
}

impl<'error> ErrorVisitor<'error> for Fields {
    fn variant(&mut self, code: &'static str) {
        self.code = code;
    }

    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>) {
        if let (Some(name), ErrorValue::Unsigned(number)) = (name, value) {
            self.seen.push((name, number));
        }
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {}

    fn end_list(&mut self) {}

    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}

    fn end_record(&mut self) {}
}

#[test]
fn a_refusal_reports_its_code_fields_and_message() {
    for (refusal, code, fields, message) in [
        (
            MultisetError::Overflow {
                before: u128::MAX,
                added: 4,
            },
            "hash-multiset-overflow",
            [("before", u128::MAX), ("added", 4)],
            "multiset population overflow: \
             340282366920938463463374607431768211455 plus 4",
        ),
        (
            MultisetError::Underflow {
                before: 2,
                removed: 3,
            },
            "hash-multiset-underflow",
            [("before", 2), ("removed", 3)],
            "multiset population underflow: 2 minus 3",
        ),
    ] {
        let mut found = Fields::default();
        refusal.visit(&mut found);
        assert_eq!((found.code, &found.seen[..]), (code, &fields[..]));
        assert_eq!(refusal.to_string(), message);
    }
}
