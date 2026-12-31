// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reads arbitrary bytes as CBOR in each profile. A read must not panic, and it
//! must give the same verdict when repeated. A sequence fed in two parts must
//! give the items and the verdict of one feed. An accepted item must transcode
//! to a deterministic encoding that the deterministic profile accepts, and a
//! refused transcode must leave the output as it was.

#![no_main]

use libfuzzer_sys::fuzz_target;
use thin_rust_cbor::{Limits, Options, Profile, Sequence, StreamError, transcode_into, validate};

const LIMITS: Limits = Limits {
    input: 1 << 16,
    output: 1 << 18,
    depth: 64,
    work: 1 << 18,
};

type Items = Vec<(u64, Vec<u8>)>;

fn sequence(parts: &[&[u8]], options: Options) -> (Items, Result<(), StreamError>) {
    let mut items = Items::new();
    let mut stream = Sequence::new(options);
    for part in parts {
        let fed = stream.feed(part, |at, item| items.push((at, item.bytes().to_vec())));
        if let Err(error) = fed {
            return (items, Err(error));
        }
    }
    let end = stream.finish();
    (items, end)
}

fuzz_target!(|input: (u16, &[u8])| {
    let (split, data) = input;
    let (head, tail) = data.split_at(usize::from(split).min(data.len()));
    let strict = Options {
        profile: Profile::Deterministic,
        limits: LIMITS,
    };
    for profile in [
        Profile::General,
        Profile::Structural,
        Profile::Deterministic,
    ] {
        let options = Options {
            profile,
            limits: LIMITS,
        };
        let verdict = validate(data, options);
        assert_eq!(verdict, validate(data, options), "a read is deterministic");
        assert_eq!(
            sequence(&[data], options),
            sequence(&[head, tail], options),
            "a split does not change a sequence"
        );
        let mut out = vec![0xff];
        match transcode_into(data, options, strict, &mut out) {
            Ok(()) => {
                assert_eq!(verdict, Ok(()), "only a valid item transcodes");
                assert!(
                    out.len() - 1 <= LIMITS.output,
                    "output stays within its limit"
                );
                let written = Options {
                    limits: Limits {
                        input: LIMITS.output,
                        ..LIMITS
                    },
                    ..strict
                };
                assert_eq!(validate(&out[1..], written), Ok(()));
            }
            Err(_) => assert_eq!(out, [0xff], "a refusal restores the output"),
        }
    }
});
