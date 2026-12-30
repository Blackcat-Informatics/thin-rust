// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Contract rules that no recorded case shows: event orders, widths, large
//! integers, deep nesting, many keys and the measured length.

#![forbid(unsafe_code)]
#![expect(
    clippy::cast_possible_truncation,
    reason = "the generators bound each value"
)]

use std::collections::BTreeMap;
use std::thread;

use thin_rust_cbor::Event::{
    BeginArray, BeginBytes, BeginMap, BeginText, Bool, Bytes, End, Negative, Null, Simple, Tag,
    Text, Undefined, Unsigned,
};
use thin_rust_cbor::{
    Error, Event, Float, Kind, Limits, Options, Profile, Reader, Width, Writer, encode,
    encode_into, validate,
};
use thin_rust_testkit::rng::SplitMix64;

const PROFILES: [Profile; 3] = [
    Profile::General,
    Profile::Structural,
    Profile::Deterministic,
];

fn options(profile: Profile) -> Options {
    Options {
        profile,
        ..Options::default()
    }
}

fn unlimited(profile: Profile) -> Options {
    Options {
        profile,
        limits: Limits {
            input: usize::MAX,
            output: usize::MAX,
            depth: usize::MAX,
            work: usize::MAX,
        },
    }
}

fn read(input: &[u8], options: Options) -> Result<Vec<Event<'_>>, Error> {
    let mut reader = Reader::new(input, options)?;
    let mut events = Vec::new();
    while let Some(event) = reader.next_event()? {
        events.push(event);
    }
    Ok(events)
}

fn refused(kind: Kind, offset: usize) -> Error {
    Error { kind, offset }
}

/// A refused event leaves the bytes that were there, and the refusal stays.
fn check_refusal(events: &[Event<'_>], profile: Profile, wanted: Error) {
    let [before @ .., last] = events else { return };
    let mut out = b"kept".to_vec();
    let mut writer = Writer::new(&mut out, options(profile));
    for event in before {
        assert_eq!(writer.event(event), Ok(()), "{profile:?} {events:?}");
    }
    assert_eq!(writer.event(last), Err(wanted), "{profile:?} {events:?}");
    assert_eq!(writer.event(&Null), Err(wanted));
    assert_eq!(writer.integer(0), Err(wanted));
    assert_eq!(writer.finish(), Err(wanted));
    assert_eq!(out, b"kept");
}

#[test]
fn each_misplaced_event_is_refused_at_its_offset_in_the_given_order() {
    let cases: &[(&[Event<'_>], Kind, usize)] = &[
        (&[Null, Null], Kind::Order, 1),
        (&[End], Kind::Order, 0),
        (&[Tag(1), End], Kind::Order, 1),
        (&[Tag(2), End], Kind::Order, 1),
        (&[BeginArray(Some(2)), Null, End], Kind::Order, 2),
        (&[BeginArray(Some(1)), Null, Null], Kind::Order, 2),
        (&[BeginArray(Some(0)), Simple(20)], Kind::Order, 1),
        (&[BeginMap(Some(1)), Null, End], Kind::Order, 2),
        (&[BeginMap(None), Null, End], Kind::Order, 2),
        (&[BeginMap(Some(1)), Null, Null, Null], Kind::Order, 3),
        (&[BeginMap(Some(u64::MAX)), End], Kind::Order, 9),
        (&[BeginBytes, Text("")], Kind::Chunk, 1),
        (&[BeginBytes, Bytes(b"ab"), BeginBytes], Kind::Chunk, 4),
        (&[BeginText, Simple(20)], Kind::Chunk, 1),
        (&[BeginText, Text("a"), Tag(1)], Kind::Chunk, 3),
        (&[BeginArray(None), Simple(20)], Kind::Simple, 1),
        (&[Tag(2), Simple(31)], Kind::Simple, 1),
    ];
    for profile in PROFILES {
        for (events, kind, offset) in cases {
            check_refusal(events, profile, refused(*kind, *offset));
        }
        for (events, offset) in [
            (&[][..], 0),
            (&[BeginArray(None), Null][..], 2),
            (&[Tag(300)][..], 3),
            (&[BeginText, Text("a")][..], 3),
        ] {
            let mut out = vec![7];
            let mut writer = Writer::new(&mut out, options(profile));
            for event in events {
                assert_eq!(writer.event(event), Ok(()));
            }
            assert_eq!(writer.finish(), Err(refused(Kind::Order, offset)));
            assert_eq!(out, [7]);
        }
    }
}

#[test]
fn a_writer_refuses_invalid_items_unless_it_is_structural() {
    // The first key takes three bytes as given and one after normalization.
    let repeated = [
        BeginMap(None),
        Tag(2),
        Bytes(&[1]),
        Null,
        Unsigned(0),
        Null,
        Unsigned(1),
    ];
    let content = [BeginArray(Some(1)), Tag(3), Unsigned(1)];
    let number = [Tag(2), Tag(2)];
    for profile in [Profile::General, Profile::Deterministic] {
        check_refusal(&repeated, profile, refused(Kind::Duplicate, 7));
        check_refusal(&content, profile, refused(Kind::TagContent, 2));
        check_refusal(&number, profile, refused(Kind::TagContent, 1));
    }
    let mut events = repeated.to_vec();
    events.extend([Null, End]);
    let bytes = encode(&events, options(Profile::Structural)).expect("a structural item");
    assert_eq!(bytes, [0xbf, 0xc2, 0x41, 1, 0xf6, 0, 0xf6, 1, 0xf6, 0xff]);
    assert_eq!(
        validate(&bytes, options(Profile::Structural)),
        Err(refused(Kind::Duplicate, 7))
    );
}

#[test]
fn a_width_is_written_only_where_the_event_admits_it() {
    let half = Float::from_f64(1.5);
    let single = Float::from_f64(100_000.0);
    let double = Float::from_f64(1.1);
    // For each event the bytes in the widths from `Immediate` to `Eight`; an
    // empty text marks a refusal.
    let cases: &[(Event<'_>, [&str; 5])] = &[
        (
            Unsigned(5),
            ["05", "1805", "190005", "1a00000005", "1b0000000000000005"],
        ),
        (
            Negative(24),
            ["", "3818", "390018", "3a00000018", "3b0000000000000018"],
        ),
        (
            Tag(256),
            ["", "", "d90100", "da00000100", "db0000000000000100"],
        ),
        (Unsigned(1 << 32), ["", "", "", "", "1b0000000100000000"]),
        (
            Bytes(&[9]),
            [
                "4109",
                "580109",
                "59000109",
                "5a0000000109",
                "5b000000000000000109",
            ],
        ),
        (
            BeginMap(Some(1)),
            ["a1", "b801", "b90001", "ba00000001", "bb0000000000000001"],
        ),
        (
            Event::Float(half),
            ["", "", "f93e00", "fa3fc00000", "fb3ff8000000000000"],
        ),
        (
            Event::Float(single),
            ["", "", "", "fa47c35000", "fb40f86a0000000000"],
        ),
        (Event::Float(double), ["", "", "", "", "fb3ff199999999999a"]),
        (Simple(19), ["f3", "", "", "", ""]),
        (Bool(true), ["f5", "", "", "", ""]),
        (Undefined, ["f7", "", "", "", ""]),
        (Simple(32), ["", "f820", "", "", ""]),
        (BeginBytes, [""; 5]),
        (BeginArray(None), [""; 5]),
    ];
    let widths = [
        Width::Immediate,
        Width::One,
        Width::Two,
        Width::Four,
        Width::Eight,
    ];
    for (event, texts) in cases {
        for (width, text) in widths.into_iter().zip(texts) {
            let mut out = Vec::new();
            let mut writer = Writer::new(&mut out, options(Profile::General));
            let written = writer.event_as(event, width);
            if text.is_empty() {
                assert_eq!(written, Err(refused(Kind::Width, 0)), "{event:?} {width:?}");
            } else {
                assert_eq!(written, Ok(()), "{event:?} {width:?}");
                assert_eq!(thin_rust_hex::encode(&out), *text);
            }
            let mut writer = Writer::new(&mut out, options(Profile::Deterministic));
            assert_eq!(
                writer.event_as(event, width),
                Err(refused(Kind::Width, 0)),
                "a deterministic writer admits no stated width"
            );
        }
    }
}

/// A refusal counts the bytes of the widths given before it.
#[test]
fn a_stated_width_counts_in_the_offset_of_a_later_refusal() {
    let mut out = Vec::new();
    let mut writer = Writer::new(&mut out, options(Profile::General));
    assert_eq!(writer.event(&BeginArray(None)), Ok(()));
    assert_eq!(writer.event_as(&Unsigned(0), Width::Two), Ok(()));
    assert_eq!(
        writer.event_as(&End, Width::Immediate),
        Err(refused(Kind::Width, 4))
    );
}

#[test]
fn integers_take_the_basic_form_up_to_64_bits_and_a_bignum_beyond() {
    let written = |value: i128| {
        PROFILES.map(|profile| {
            let mut out = Vec::new();
            let mut writer = Writer::new(&mut out, options(profile));
            assert_eq!(writer.integer(value), Ok(()));
            assert_eq!(writer.finish(), Ok(()));
            thin_rust_hex::encode(&out)
        })
    };
    let top = i128::from(u64::MAX);
    for (value, text) in [
        (0, "00".to_owned()),
        (-1, "20".to_owned()),
        (top, format!("1b{}", "f".repeat(16))),
        (-top - 1, format!("3b{}", "f".repeat(16))),
        (top + 1, "c249010000000000000000".to_owned()),
        (-top - 2, "c349010000000000000000".to_owned()),
        (i128::MAX, format!("c2507f{}", "f".repeat(30))),
        (i128::MIN, format!("c3507f{}", "f".repeat(30))),
    ] {
        assert_eq!(written(value), [text.clone(), text.clone(), text]);
    }
    for (negative, magnitude, wanted) in [
        (false, &[][..], &[0][..]),
        (true, &[0, 0], &[0x20]),
        (false, &[0; 12], &[0]),
        (true, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 1], &[0x21]),
    ] {
        for profile in PROFILES {
            let mut out = Vec::new();
            let mut writer = Writer::new(&mut out, options(profile));
            assert_eq!(writer.bignum(negative, magnitude), Ok(()));
            assert_eq!(writer.finish(), Ok(()));
            assert_eq!(out, wanted);
        }
    }
}

#[test]
fn a_large_integer_needs_the_level_of_its_tag() {
    let limits = Limits {
        depth: 0,
        ..Limits::default()
    };
    for profile in PROFILES {
        let mut out = Vec::new();
        let mut writer = Writer::new(&mut out, Options { profile, limits });
        assert_eq!(writer.integer(i128::MAX), Err(refused(Kind::Depth, 0)));
        let mut writer = Writer::new(&mut out, Options { profile, limits });
        assert_eq!(writer.integer(-1), Ok(()));
    }
}

/// Every half widens to the double of its value and is written back as itself.
/// The value comes from the definition of the format: a fraction and a power
/// of two.
#[test]
fn every_half_keeps_its_value_and_its_bits() {
    for bits in 0..=u16::MAX {
        let [high, low] = bits.to_be_bytes();
        let input = [0xf9, high, low];
        let events = read(&input, options(Profile::Deterministic)).expect("a half");
        let [Event::Float(value)] = events[..] else {
            panic!("{events:?} is no float");
        };
        let (exponent, fraction) = (bits >> 10 & 31, bits & 1023);
        let sign = if bits >> 15 == 0 { 1.0 } else { -1.0 };
        if exponent == 31 {
            let wanted = u64::from(bits >> 15) << 63 | 0x7ff << 52 | u64::from(fraction) << 42;
            assert_eq!(value.to_bits(), wanted);
        } else {
            let (whole, power) = if exponent == 0 {
                (0, -14)
            } else {
                (1024, i32::from(exponent) - 15)
            };
            let wanted = sign * f64::from(whole + fraction) / 1024.0 * 2_f64.powi(power);
            assert_eq!(value.to_bits(), wanted.to_bits(), "{bits:04x}");
        }
        assert_eq!(encode(&events, Options::default()), Ok(input.to_vec()));
    }
}

/// A single has the value that the conversion of the host gives it, and a
/// double is narrowed exactly where that conversion restores it.
#[test]
fn singles_agree_with_the_conversion_of_the_host() {
    let mut random = SplitMix64::new(3);
    for round in 0..20_000 {
        let mut bits = random.next_u64();
        if round % 2 == 0 {
            // Near the edges of both formats, with few fraction bits.
            let exponent = [
                872, 874, 896, 897, 998, 999, 1008, 1009, 1038, 1039, 1150, 1151,
            ];
            let exponent = exponent[random.below_usize(exponent.len())];
            bits = bits & 1 << 63 | exponent << 52 | (bits & 0xfff) << (random.below(41));
        }
        let value = f64::from_bits(bits);
        if value.is_nan() {
            continue;
        }
        let single = value as f32;
        let bytes = encode(&[Event::Float(Float::from_f64(value))], Options::default());
        let bytes = bytes.expect("a float");
        let exact = f64::from(single).to_bits() == bits;
        assert_eq!(bytes.len() <= 5, exact, "{bits:016x}");
        let mut wide = vec![0xfa];
        wide.extend(single.to_be_bytes());
        let events = read(&wide, Options::default()).expect("a single");
        assert_eq!(events, [Event::Float(Float::from_f64(f64::from(single)))]);
        assert_eq!(
            read(&bytes, options(Profile::Deterministic)),
            Ok(vec![Event::Float(Float::from_bits(bits))])
        );
    }
}

/// Nesting costs heap storage alone: each form is read in every profile that
/// admits it and written in every profile on a stack that holds no recursion.
#[test]
fn a_hundred_thousand_levels_fit_a_small_stack() {
    const LEVELS: usize = 100_000;
    // The bytes that open a level and those that close it.
    let levels: [(&[u8], &[u8]); 7] = [
        (&[0x81], &[]),
        (&[0x9f], &[0xff]),
        (&[0xc1], &[]),
        (&[0xa1], &[0]),
        (&[0xbf], &[0, 0xff]),
        (&[0xa1, 0], &[]),
        (&[0xa1, 0x81, 0xc1], &[0]),
    ];
    let work = move || {
        for (open, close) in levels {
            let depth = open.iter().filter(|byte| **byte != 0).count();
            let count = LEVELS.div_ceil(depth);
            let mut input = open.repeat(count);
            input.push(0);
            input.extend(close.repeat(count));
            let definite = close.last() != Some(&0xff);
            let mut limits = unlimited(Profile::General).limits;
            limits.depth = count * depth;
            let profile = Profile::General;
            let mut shallow = Options { profile, limits };
            shallow.limits.depth -= 1;
            let refusal = validate(&input, shallow).expect_err("one level too many");
            assert_eq!(refusal.kind, Kind::Depth);
            let events = read(&input, unlimited(Profile::Structural)).expect("events");
            for profile in PROFILES {
                let options = Options { profile, limits };
                if definite || profile != Profile::Deterministic {
                    assert_eq!(validate(&input, options), Ok(()));
                }
                let written = encode(&events, options).expect("the levels are written");
                if definite || profile != Profile::Deterministic {
                    assert_eq!(written, input);
                } else {
                    assert_eq!(validate(&written, options), Ok(()));
                }
            }
        }
    };
    let run = thread::Builder::new().stack_size(128 << 10).spawn(work);
    run.expect("a thread").join().expect("no overflow");
}

/// The key `at` of a map, with a long prefix that all keys share.
fn long_key(at: u32) -> Vec<u8> {
    let mut key = vec![0x55; 40];
    key.extend(at.to_be_bytes());
    key
}

/// A key that differs from the others only between two long runs.
fn middle_key(at: u32) -> Vec<u8> {
    let mut key = vec![0x55; 20];
    key.extend(at.to_be_bytes());
    key.resize(44, 0x55);
    key
}

/// A key of zeros but for the one bit `at`. All have one length.
fn one_bit_key(at: u32) -> Vec<u8> {
    let mut key = vec![0; 125];
    key[at as usize / 8] = 0x80 >> (at % 8);
    key
}

/// A key of `at` zeros, which differs from the others in its length alone.
fn zero_key(at: u32) -> Vec<u8> {
    vec![0; at as usize]
}

/// Whatever the shape and order of the keys, a repeated key is found where it
/// stands, however far it is from the first, and the writer sorts the rest.
#[test]
fn many_keys_are_compared_and_sorted_in_any_order() {
    const KEYS: u32 = 1000;
    let mut random = SplitMix64::new(11);
    let ascending: Vec<u32> = (0..KEYS).collect();
    let mut shuffled = ascending.clone();
    for at in (1..shuffled.len()).rev() {
        shuffled.swap(at, random.below_usize(at + 1));
    }
    let descending: Vec<u32> = ascending.iter().rev().copied().collect();
    let mut maps: Vec<Vec<Vec<u8>>> = Vec::new();
    for order in [&ascending, &descending, &shuffled] {
        maps.push(order.iter().map(|at| long_key(*at)).collect());
    }
    for shape in [middle_key, one_bit_key, zero_key] {
        maps.push(shuffled.iter().map(|at| shape(*at)).collect());
    }
    for keys in maps {
        let mut events = vec![BeginMap(None)];
        for key in &keys {
            events.extend([Bytes(key), Null]);
        }
        events.push(End);
        let sorted = encode(&events, options(Profile::Deterministic)).expect("distinct keys");
        // A shorter string has the lesser head, so length comes first.
        let mut ordered: Vec<&[u8]> = keys.iter().map(Vec::as_slice).collect();
        ordered.sort_unstable_by_key(|key| (key.len(), *key));
        let mut wanted = vec![BeginMap(Some(u64::from(KEYS)))];
        for key in ordered {
            wanted.extend([Bytes(key), Null]);
        }
        wanted.push(End);
        assert_eq!(read(&sorted, options(Profile::Deterministic)), Ok(wanted));
        // One byte opens the map. A pair has the head of its key, the key and
        // a byte of value.
        let pairs = keys.iter().map(|key| match key.len() {
            0..24 => key.len() + 2,
            24..256 => key.len() + 3,
            _ => key.len() + 4,
        });
        let offset = 1 + pairs.sum::<usize>();
        for repeated in [&keys[0], &keys[500], &keys[999]] {
            events.pop();
            events.extend([Bytes(repeated), Null, End]);
            let structural = options(Profile::Structural);
            let input = encode(&events, structural).expect("a well-formed map");
            let wanted = Err(refused(Kind::Duplicate, offset));
            assert_eq!(validate(&input, Options::default()), wanted);
            assert_eq!(validate(&input, structural), wanted);
            assert_eq!(encode(&events, Options::default()), wanted.map(|()| input));
            events.truncate(events.len() - 3);
            events.push(End);
        }
    }
}

/// The charges of the open keys add up in full, however much the keys share.
#[test]
fn keys_with_a_long_shared_prefix_are_each_charged_in_full() {
    let keys: Vec<Vec<u8>> = (0..20).map(long_key).collect();
    let mut events = vec![BeginMap(Some(20))];
    for key in &keys {
        events.extend([Bytes(key), Null]);
    }
    events.push(End);
    let input = encode(&events, options(Profile::Structural)).expect("a map");
    // A key of 44 bytes is encoded in 46 and followed by a byte of value.
    let (charge, last) = (20 * (16 + 46), 1 + 19 * 47);
    for (work, wanted) in [
        (charge, Ok(())),
        (charge - 1, Err(refused(Kind::Work, last))),
    ] {
        for profile in PROFILES {
            let mut options = options(profile);
            options.limits.work = work;
            assert_eq!(validate(&input, options), wanted, "{profile:?}");
        }
        for profile in [Profile::General, Profile::Deterministic] {
            let mut options = options(profile);
            options.limits.work = work;
            let written = encode(&events, options);
            assert_eq!(written, wanted.map(|()| input.clone()), "{profile:?}");
        }
    }
}

/// Deterministic order follows the encoding of a key, in which negative zero
/// keeps its sign, although it equals zero as a key.
#[test]
fn a_negative_zero_key_is_ordered_by_its_encoding() {
    let deterministic = options(Profile::Deterministic);
    // The keys are 1.0 and -0.0. Zero without a sign would come first.
    let ordered = [0xa2, 0xf9, 0x3c, 0, 0, 0xf9, 0x80, 0, 0];
    let reversed = [0xa2, 0xf9, 0x80, 0, 0, 0xf9, 0x3c, 0, 0];
    assert_eq!(validate(&ordered, deterministic), Ok(()));
    assert_eq!(
        validate(&reversed, deterministic),
        Err(refused(Kind::KeyOrder, 5))
    );
    let events = read(&reversed, Options::default()).expect("a valid map");
    assert_eq!(encode(&events, deterministic), Ok(ordered.to_vec()));
}

/// The bound of a sequence item is `start + input`, which does not overflow.
#[test]
fn a_sequence_item_takes_the_largest_start_and_input_bound() {
    let input = [0x00, 0x82, 0x01, 0x02];
    for bound in [Limits::default().input, usize::MAX - 1, usize::MAX] {
        let mut options = Options::default();
        options.limits.input = bound;
        assert_eq!(Reader::item(&input, 1, options).finish_item(), Ok(4));
        assert_eq!(
            Reader::item(&input[..3], 1, options).finish_item(),
            Err(refused(Kind::Truncated, 3))
        );
        for start in [input.len(), usize::MAX - 1, usize::MAX] {
            assert_eq!(
                Reader::item(&input, start, options).finish_item(),
                Err(refused(Kind::Truncated, 4)),
                "{start} {bound}"
            );
        }
    }
}

/// The verdict is for an input that is one item: a byte after an invalid item
/// is reported in its place.
#[test]
fn bytes_after_an_invalid_structural_item_are_trailing() {
    let structural = options(Profile::Structural);
    for (input, kind, offset) in [
        (&[0xa2, 0, 0, 0, 0][..], Kind::Duplicate, 3),
        (&[0xc2, 0], Kind::TagContent, 1),
    ] {
        let finish = Reader::new(input, structural).and_then(Reader::finish);
        assert_eq!(finish, Err(refused(kind, offset)));
        let longer = [input, &[0]].concat();
        let trailing = refused(Kind::Trailing, input.len());
        assert_eq!(
            Reader::new(&longer, structural).and_then(Reader::finish),
            Err(trailing)
        );
    }
}

/// An item as a tree, from which one value gives many encodings.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Item {
    Integer(bool, u64),
    Large(bool, Vec<u8>),
    Bytes(Vec<u8>),
    Text(String),
    Simple(u8),
    Float(u64),
    Array(Vec<Self>),
    Map(BTreeMap<Self, Self>),
    Tag(u64, Box<Self>),
}

fn small(random: &mut SplitMix64) -> Item {
    let negative = random.below(2) == 0;
    match random.below(6) {
        0 => Item::Integer(negative, random.below(30)),
        1 => Item::Integer(negative, random.next_u64() >> random.below(64)),
        2 => {
            let mut digits = vec![1 + u8::from(negative)];
            digits.extend(random.next_u64().to_be_bytes());
            Item::Large(negative, digits)
        }
        3 => Item::Bytes(vec![7; random.below_usize(30)]),
        4 => Item::Text("é".repeat(random.below_usize(15))),
        _ => match random.below(3) {
            0 => Item::Simple(random.below(24) as u8),
            1 => Item::Simple(32 + random.below(224) as u8),
            _ => Item::Float(FLOATS[random.below_usize(FLOATS.len())]),
        },
    }
}

/// Floats of each preferred width that all differ as keys. Three of them have
/// a sign that a comparison of keys ignores.
const FLOATS: [u64; 9] = [
    0x3ff8_0000_0000_0000,
    0x3ff1_9999_9999_999a,
    0x40f8_6a00_0000_0000,
    0x7ff0_0000_0000_0000,
    0xfff0_0000_0000_0000,
    0x8000_0000_0000_0000,
    0xfff8_0000_0000_0000,
    0xfff4_0000_0000_0000,
    0x7ff8_0000_0000_0001,
];

fn item(random: &mut SplitMix64, depth: u32) -> Item {
    let most = if random.below(8) == 0 { 30 } else { 4 };
    let len = random.below_usize(most);
    match random.below(if depth == 0 { 1 } else { 5 }) {
        1 => Item::Array((0..len).map(|_| item(random, depth - 1)).collect()),
        2 | 3 => Item::Map(
            (0..len)
                .map(|_| (item(random, depth - 1), item(random, depth - 1)))
                .collect(),
        ),
        4 => Item::Tag(4 + random.below(300), Box::new(item(random, depth - 1))),
        _ => small(random),
    }
}

/// Give the events of an item. With a source of choices the lengths, chunks,
/// order of pairs and leading zeros vary, and none of them changes the item.
fn spell<'a>(item: &'a Item, choices: &mut Option<SplitMix64>, events: &mut Vec<Event<'a>>) {
    let mut chance = |bound: usize| {
        choices
            .as_mut()
            .map_or(0, |random| random.below_usize(bound))
    };
    match item {
        Item::Integer(negative, value) => events.push(if *negative {
            Negative(*value)
        } else {
            Unsigned(*value)
        }),
        Item::Large(negative, digits) => {
            events.push(Tag(2 + u64::from(*negative)));
            if chance(2) == 0 {
                events.push(Bytes(digits));
            } else {
                let cut = chance(digits.len());
                let zeros = &[0; 9][..chance(9)];
                let (first, rest) = digits.split_at(cut);
                events.extend([BeginBytes, Bytes(zeros), Bytes(first), Bytes(rest), End]);
            }
        }
        Item::Bytes(bytes) if chance(2) == 0 => events.push(Bytes(bytes)),
        Item::Bytes(bytes) => {
            let (first, rest) = bytes.split_at(chance(bytes.len() + 1));
            events.extend([BeginBytes, Bytes(first), Bytes(&[]), Bytes(rest), End]);
        }
        Item::Text(text) if chance(2) == 0 => events.push(Text(text)),
        Item::Text(text) => {
            let (first, rest) = text.split_at(chance(text.len() / 2 + 1) * 2);
            events.extend([BeginText, Text(first), Text(rest), End]);
        }
        Item::Simple(20 | 21) => events.push(Bool(*item == Item::Simple(21))),
        Item::Simple(22) => events.push(Null),
        Item::Simple(23) => events.push(Undefined),
        Item::Simple(value) => events.push(Simple(*value)),
        Item::Float(bits) => events.push(Event::Float(Float::from_bits(*bits))),
        Item::Array(items) => {
            let count = (chance(2) == 0).then_some(items.len() as u64);
            events.push(BeginArray(count));
            for item in items {
                spell(item, choices, events);
            }
            events.push(End);
        }
        Item::Map(pairs) => {
            let count = (chance(2) == 0).then_some(pairs.len() as u64);
            events.push(BeginMap(count));
            let mut pairs: Vec<_> = pairs.iter().collect();
            for at in (1..pairs.len()).rev() {
                pairs.swap(at, at - chance(at + 1));
            }
            for (key, value) in pairs {
                spell(key, choices, events);
                spell(value, choices, events);
            }
            events.push(End);
        }
        Item::Tag(number, content) => {
            events.push(Tag(*number));
            spell(content, choices, events);
        }
    }
}

/// The deterministic encoding by its definition: the encoded pairs of each map
/// in the order of their encoded keys.
fn model(item: &Item, out: &mut Vec<u8>) {
    let mut head = |major: u8, argument: u64| match argument {
        0..24 => out.push(major << 5 | argument as u8),
        24..256 => out.extend([major << 5 | 0x18, argument as u8]),
        _ => out.extend([major << 5 | 0x19, (argument >> 8) as u8, argument as u8]),
    };
    match item {
        Item::Array(items) => {
            head(4, items.len() as u64);
            for item in items {
                model(item, out);
            }
        }
        Item::Map(pairs) => {
            head(5, pairs.len() as u64);
            let mut encoded = BTreeMap::new();
            for (key, value) in pairs {
                let (mut bytes, mut rest) = (Vec::new(), Vec::new());
                model(key, &mut bytes);
                model(value, &mut rest);
                assert_eq!(encoded.insert(bytes, rest), None);
            }
            for (key, value) in encoded {
                out.extend(key);
                out.extend(value);
            }
        }
        Item::Tag(number, content) => {
            head(6, *number);
            model(content, out);
        }
        scalar => {
            let mut events = Vec::new();
            spell(scalar, &mut None, &mut events);
            assert_eq!(encode_into(&events, Options::default(), out), Ok(()));
        }
    }
}

/// The spelling of an item does not change its deterministic encoding, and
/// both writers and the reader agree on every event and bound of it.
#[test]
fn every_spelling_of_an_item_has_one_deterministic_encoding() {
    for seed in 0..300 {
        let mut random = SplitMix64::new(seed);
        let item = item(&mut random, 3);
        let mut wanted = Vec::new();
        model(&item, &mut wanted);
        let work = random.below_usize(400);
        let mut choices = Some(random);
        for _ in 0..3 {
            let mut events = Vec::new();
            spell(&item, &mut choices, &mut events);
            let general = encode(&events, Options::default()).expect("a valid item");
            assert_eq!(read(&general, Options::default()).as_ref(), Ok(&events));
            for (profile, bytes) in [
                (Profile::General, &general),
                (Profile::Deterministic, &wanted),
            ] {
                let mut options = options(profile);
                assert_eq!(encode(&events, options).as_ref(), Ok(bytes), "{seed}");
                assert_eq!(validate(bytes, options), Ok(()), "{seed}");
                options.limits.output = bytes.len();
                assert_eq!(encode(&events, options).as_ref(), Ok(bytes), "{seed}");
                options.limits.output -= 1;
                let refusal = refused(Kind::Output, bytes.len() - 1);
                assert_eq!(encode(&events, options), Err(refusal), "{seed}");
            }
            // The charge of a key does not depend on who reads or writes it.
            let results = [Profile::General, Profile::Deterministic].map(|profile| {
                let mut options = options(profile);
                options.limits.work = work;
                encode(&events, options).map(|_bytes| ())
            });
            let mut options = Options::default();
            options.limits.work = work;
            assert_eq!(results, [validate(&general, options); 2], "{seed}");
        }
    }
}

/// A key is refused in any spelling once the map has an equal one.
#[test]
fn a_key_repeated_in_another_spelling_is_a_duplicate() {
    for seed in 0..300 {
        let mut random = SplitMix64::new(seed);
        let mut pairs = BTreeMap::new();
        for _ in 0..=random.below(20) {
            pairs.insert(item(&mut random, 2), Item::Simple(22));
        }
        let at = random.below_usize(pairs.len());
        let mut choices = Some(random);
        let mut events = vec![BeginMap(None)];
        for (key, value) in &pairs {
            spell(key, &mut choices, &mut events);
            spell(value, &mut choices, &mut events);
        }
        let mut before = events.clone();
        before.push(End);
        let offset = encode(&before, Options::default()).expect("distinct keys");
        let wanted = Err(refused(Kind::Duplicate, offset.len() - 1));
        let (key, _) = pairs.iter().nth(at).expect("a key");
        spell(key, &mut choices, &mut events);
        events.extend([Null, End]);
        let input = encode(&events, options(Profile::Structural)).expect("a structural item");
        for profile in [Profile::General, Profile::Structural] {
            assert_eq!(validate(&input, options(profile)), wanted, "{seed}");
        }
        for profile in [Profile::General, Profile::Deterministic] {
            assert_eq!(
                encode(&events, options(profile)).map(|_| ()),
                wanted,
                "{seed}"
            );
        }
    }
}

/// The bound of a deterministic writer holds for the length that the item has
/// with every open part closed as it stands, after each event.
#[test]
fn a_deterministic_writer_measures_each_event_in_its_final_form() {
    let text = "x".repeat(24);
    let mut events = vec![(BeginArray(None), 1)];
    events.extend((2..=24).map(|length| (Unsigned(0), length)));
    events.extend([
        // The 24th item lengthens the head of the array.
        (Tag(1), 26),
        // Tag 2 or 3 without content is zero, and leading zeros add nothing.
        (Tag(3), 27),
        (BeginBytes, 27),
        (Bytes(&[0; 40]), 27),
        (Bytes(&[1; 8]), 35),
        (Bytes(&[1]), 37),
        (End, 37),
        (BeginMap(None), 38),
        // A key without a value adds its bytes alone.
        (Text("a"), 40),
        (Null, 41),
        (Unsigned(0), 42),
        (BeginText, 43),
        (Text(&text), 68),
        (End, 68),
        (End, 68),
        (BeginArray(Some(300)), 71),
    ]);
    for limit in 0..71 {
        let mut options = options(Profile::Deterministic);
        options.limits.output = limit;
        let mut out = Vec::new();
        let mut writer = Writer::new(&mut out, options);
        let refusal = events
            .iter()
            .position(|(event, _)| writer.event(event).is_err());
        let first = events.iter().position(|(_, length)| *length > limit);
        assert_eq!(refusal, first, "{limit}");
        assert_eq!(writer.finish(), Err(refused(Kind::Output, limit)));
    }
}

/// The profiles nest: a deterministic item is valid, and an item is valid
/// exactly when the structural verdict says so. No input panics.
#[test]
fn the_profiles_agree_on_arbitrary_bytes() {
    let mut random = SplitMix64::new(5);
    // Heads of every kind with small arguments, so that items often complete.
    let bytes = [
        0x00, 0x01, 0x18, 0x20, 0x40, 0x41, 0x42, 0x5f, 0x60, 0x61, 0x7f, 0x80, 0x81, 0x82, 0x9f,
        0xa0, 0xa1, 0xa2, 0xbf, 0xc1, 0xc2, 0xc3, 0xd8, 0xf4, 0xf6, 0xf8, 0xf9, 0xff, 0x1c, 0xfb,
    ];
    let mut valid = 0;
    for _ in 0..50_000 {
        let input: Vec<u8> = (0..random.below(14))
            .map(|_| match random.below(16) {
                0 => random.next_u64() as u8,
                _ => bytes[random.below_usize(bytes.len())],
            })
            .collect();
        let general = validate(&input, Options::default());
        let mut reader = Reader::new(&input, options(Profile::Structural)).expect("short");
        let end = loop {
            match reader.next_event() {
                Ok(Some(_)) => {}
                Ok(None) => break reader.validity().expect("a verdict"),
                Err(error) => break Err(error),
            }
        };
        assert_eq!(end.is_ok(), general.is_ok(), "{input:02x?}");
        if reader.validity().is_some() {
            assert_eq!(end, general, "{input:02x?}");
        }
        let deterministic = validate(&input, options(Profile::Deterministic));
        if let Ok(events) = read(&input, Options::default()) {
            valid += 1;
            let rewrite = encode(&events, options(Profile::Deterministic));
            let rewrite = rewrite.expect("a valid item has a deterministic encoding");
            assert_eq!(deterministic.is_ok(), rewrite == input, "{input:02x?}");
        } else {
            assert!(deterministic.is_err(), "{input:02x?}");
        }
    }
    assert!(valid > 1000, "{valid} valid items test the agreement");
}
