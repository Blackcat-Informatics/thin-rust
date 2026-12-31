// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate. An
//! item cut short is refused in every profile. An altered item gives one verdict
//! for a whole and a split feed, and a refused transcode leaves its output as
//! it was. No read panics.

#![forbid(unsafe_code)]

use thin_rust_cbor::{Limits, Options, Profile, Sequence, StreamError, transcode_into, validate};

const PROFILES: [Profile; 3] = [
    Profile::General,
    Profile::Structural,
    Profile::Deterministic,
];

/// Items that cover nested containers, sorted keys, both string types, a
/// bignum, floats of each width, and the indefinite forms.
const ITEMS: [&[u8]; 4] = [
    b"\xa2\x01\x82\x20\xf5\x61\x61\xa1\x41\x00\xf6",
    b"\x83\xc2\x49\x01\x00\x00\x00\x00\x00\x00\x00\x00\xf9\x3c\x00\xfb\x3f\xf1\x99\x99\x99\x99\x99\x9a",
    b"\x9f\x7f\x61\x61\x62\xc3\xa9\xff\x5f\x41\x01\xff\xbf\x01\x02\xff\xff",
    b"\xd8\x20\x78\x18a text of 24 UTF-8 bytes",
];

fn options(profile: Profile) -> Options {
    Options {
        profile,
        limits: Limits {
            input: 1 << 12,
            output: 1 << 12,
            depth: 16,
            work: 1 << 12,
        },
    }
}

fn feed(parts: [&[u8]; 2], options: Options) -> (Vec<(u64, usize)>, Result<(), StreamError>) {
    let mut items = Vec::new();
    let mut stream = Sequence::new(options);
    let end = parts
        .iter()
        .try_for_each(|part| {
            stream
                .feed(part, |at, item| items.push((at, item.bytes().len())))
                .map(|_| ())
        })
        .and_then(|()| stream.finish());
    (items, end)
}

#[test]
fn an_item_cut_short_is_refused_at_every_byte() {
    for item in ITEMS {
        assert_eq!(validate(item, options(Profile::General)), Ok(()));
        for profile in PROFILES {
            for cut in 0..item.len() {
                assert!(
                    validate(&item[..cut], options(profile)).is_err(),
                    "{profile:?} read {item:02x?} cut at {cut}"
                );
            }
        }
    }
}

#[test]
fn an_altered_item_gives_one_verdict_and_a_refusal_restores_the_output() {
    for item in ITEMS {
        for bit in 0..item.len() * 8 {
            let mut altered = item.to_vec();
            altered[bit / 8] ^= 1 << (bit % 8);
            for profile in PROFILES {
                let read = options(profile);
                let once = feed([&altered, &[]], read);
                let (head, tail) = altered.split_at(bit / 8);
                assert_eq!(once, feed([head, tail], read), "{profile:?} bit {bit}");
                let mut out = vec![0xff];
                let strict = options(Profile::Deterministic);
                if transcode_into(&altered, read, strict, &mut out).is_ok() {
                    assert_eq!(validate(&altered, read), Ok(()));
                    assert_eq!(validate(&out[1..], strict), Ok(()));
                } else {
                    assert_eq!(out, [0xff], "{profile:?} bit {bit}");
                }
            }
        }
    }
}
