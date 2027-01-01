// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What holds for the CBOR readers on any bytes. The fuzz target and the corpus
//! test both call it.

use thin_rust_cbor::{
    Error, Limits, Options, Profile, Reader, Sequence, StreamError, transcode_into, validate,
};

const LIMITS: Limits = Limits {
    input: 1 << 16,
    output: 1 << 18,
    depth: 32,
    work: 1 << 16,
};

/// The items with their places, and the refusal.
type Items = (Vec<(u64, Vec<u8>)>, Option<StreamError>);

fn events(data: &[u8], options: Options) -> (Vec<String>, Option<Error>) {
    let mut events = Vec::new();
    let mut reader = match Reader::new(data, options) {
        Ok(reader) => reader,
        Err(error) => return (events, Some(error)),
    };
    loop {
        match reader.next_event() {
            Ok(Some(event)) => events.push(format!("{event:?}")),
            Ok(None) => return (events, reader.finish().err()),
            Err(error) => return (events, Some(error)),
        }
    }
}

fn sequence(data: &[u8], options: Options, width: usize) -> Items {
    let mut items = Vec::new();
    let mut reader = Sequence::new(options);
    for chunk in data.chunks(width) {
        let fed = reader.feed(chunk, |at, item| items.push((at, item.bytes().to_vec())));
        if let Err(error) = fed {
            return (items, Some(error));
        }
    }
    let end = reader.finish().err();
    (items, end)
}

/// A reading is the same when it is repeated and for every width of its chunks. A
/// document is accepted if and only if a sequence holds it as its one item. An
/// accepted document has one deterministic encoding, and a refused one writes nothing.
///
/// The encoding is read and written as it stands, unless it exceeds the input limit. The
/// order of its keys can need more work than the document did, so the second reading has
/// a higher limit for that.
///
/// # Panics
///
/// Panics when one of these does not hold.
pub fn check(data: &[u8]) {
    for profile in [
        Profile::General,
        Profile::Structural,
        Profile::Deterministic,
    ] {
        let options = Options {
            profile,
            limits: LIMITS,
        };
        let (read, refusal) = events(data, options);
        let again = events(data, options);
        assert_eq!((&read, &refusal), (&again.0, &again.1));
        assert_eq!(validate(data, options).err(), refusal);

        let split = sequence(data, options, 1);
        let mut next = 0;
        for (at, item) in &split.0 {
            assert_eq!(
                *at, next as u64,
                "an item begins where the one before it ends"
            );
            let end = next + item.len();
            assert_eq!(data.get(next..end), Some(item.as_slice()));
            next = end;
        }
        for width in [2, 7, 64, data.len().max(1)] {
            assert_eq!(sequence(data, options, width), split, "chunks of {width}");
        }
        let one = split.1.is_none() && split.0.len() == 1;
        assert_eq!(one, refusal.is_none(), "{refusal:?} {split:?}");
    }

    let general = Options {
        profile: Profile::General,
        limits: LIMITS,
    };
    let strict = Options {
        profile: Profile::Deterministic,
        limits: LIMITS,
    };
    let mut out = vec![0xaa];
    let encoded = transcode_into(data, general, strict, &mut out);
    assert_eq!(encoded.is_ok(), validate(data, general).is_ok());
    if encoded.is_err() {
        assert_eq!(out, [0xaa], "a refusal restores the output");
        return;
    }
    let bytes = out.split_off(1);
    assert!(bytes.len() <= LIMITS.output);
    if bytes.len() <= LIMITS.input {
        let sorted = Options {
            profile: Profile::Deterministic,
            limits: Limits {
                work: LIMITS.output,
                ..LIMITS
            },
        };
        assert_eq!(validate(&bytes, sorted), Ok(()));
        assert_eq!(transcode_into(&bytes, sorted, sorted, &mut out), Ok(()));
        assert_eq!(out[1..], bytes);
    }
}
