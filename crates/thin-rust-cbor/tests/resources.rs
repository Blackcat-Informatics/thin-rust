// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Event boundaries, resource accounting and streaming publication.
#![forbid(unsafe_code)]
use thin_rust_cbor::{
    Decoder, Encoder, Error, Event, Float, Fragment, Fragments, Kind, NaNKeyPolicy, Options,
    Profile, Reader, SendError, Sequence, Status, Workspace, Writer, forward, staged,
    transcode_into, validate,
};
use thin_rust_testkit::check_splits;

fn strict() -> Options {
    Options {
        profile: Profile::Deterministic,
        ..Options::default()
    }
}

#[test]
fn sign_policy_applies_inside_map_values_used_as_keys() {
    let input = b"\xa2\xa1\x00\xf9\x7e\x00\x01\xa1\x00\xf9\xfe\x00\x02";
    let error = Error {
        kind: Kind::Duplicate,
        offset: 7,
    };
    for profile in [
        Profile::General,
        Profile::Structural,
        Profile::Deterministic,
    ] {
        let options = Options {
            profile,
            ..Options::default()
        };
        assert_eq!(validate(input, options), Ok(()));
        let mut reader = Reader::new(input, options)
            .expect("small")
            .with_nan_policy(NaNKeyPolicy::IgnoreSign);
        if profile == Profile::Structural {
            while reader.next_event().expect("structural").is_some() {}
            assert_eq!(reader.validity(), Some(Err(error)));
        }
        assert_eq!(reader.finish(), Err(error));
    }
    let mut out = vec![9];
    let mut writer = Writer::new(&mut out, strict()).with_nan_policy(NaNKeyPolicy::IgnoreSign);
    for event in [
        Event::BeginMap(Some(2)),
        Event::Float(Float::from_bits(0x7ff0_0000_0000_0001)),
        Event::Null,
    ] {
        writer.event(&event).expect("first key");
    }
    assert_eq!(
        writer.event(&Event::Float(Float::from_bits(0xfff0_0000_0000_0001))),
        Err(Error {
            kind: Kind::Duplicate,
            offset: 11
        })
    );
    assert_eq!(out, [9]);
}

#[test]
fn bulk_and_scalar_agree_at_head_transitions_and_on_malformed_tails() {
    for value in [1, 24, 256, 65536, 1 << 40] {
        for len in [31usize, 32, 33, 65] {
            let mut bytes = Vec::new();
            let mut writer = Writer::new(&mut bytes, strict());
            writer.event(&Event::BeginArray(None)).expect("array");
            writer.write_unsigned(&vec![value; len]).expect("run");
            writer.event(&Event::Null).expect("different type");
            writer.event(&Event::End).expect("end");
            writer.finish().expect("complete");
            let mut reader = Reader::new(&bytes, strict()).expect("fits");
            assert_eq!(
                reader.next_event(),
                Ok(Some(Event::BeginArray(Some(len as u64 + 1))))
            );
            let mut values = [0; 70];
            assert_eq!(reader.read_unsigned(&mut values), Ok(len));
            assert_eq!(values[..len], vec![value; len]);
            assert_eq!(reader.next_event(), Ok(Some(Event::Null)));
            assert_eq!(reader.finish(), Ok(()));
            *bytes.last_mut().expect("tail") = 0x19;
            assert_eq!(
                validate(&bytes, strict()),
                Err(Error {
                    kind: Kind::Truncated,
                    offset: bytes.len()
                })
            );
        }
    }
    let mut input = vec![0x98, 32];
    for _ in 0..32 {
        input.extend([24, 24]);
    }
    input[43] = 0;
    assert_eq!(
        validate(&input, strict()),
        Err(Error {
            kind: Kind::NonShortest,
            offset: 42
        })
    );
}

#[test]
fn sequences_and_fragments_survive_transport_splits() {
    let input = b"\x82\x19\x01\x03\x63\xe3\x81\x82\xa1\x01\x82\x02\x03\xf6";
    let expected = vec![
        (0, input[..8].to_vec()),
        (8, input[8..13].to_vec()),
        (13, vec![246]),
    ];
    check_splits(input, &expected, |a, b| {
        let mut stream = Sequence::new(strict());
        let mut items = Vec::new();
        for chunk in [a, b] {
            stream
                .feed(chunk, |at, item| items.push((at, item.bytes().to_vec())))
                .expect("valid stream");
        }
        stream.finish().expect("complete");
        items
    });
    let mut seq = Sequence::new(strict());
    assert_eq!(
        seq.feed(&input[..7], |_, _| unreachable!()),
        Ok(Status::Incomplete)
    );
    assert_eq!(seq.finish().expect_err("partial").offset, 7);
    let text = b"\x7f\x65a\xf0\x9f\x98\x81\x61b\xff";
    check_splits(text, &String::from("a😁b"), |a, b| {
        let mut out = String::new();
        let mut stream = Fragments::new(Options::default());
        for part in [a, b] {
            stream
                .feed(part, |piece| {
                    if let Fragment::Text(s) = piece {
                        out.push_str(s);
                    }
                })
                .expect("legal split");
        }
        stream.finish().expect("complete");
        out
    });
    let mut stream = Fragments::new(Options::default());
    assert_eq!(
        stream.feed(b"\x7f\x61\xc2\x61\xa2\xff", |_| ()),
        Err(Error {
            kind: Kind::Utf8,
            offset: 2
        })
    );
}

#[test]
fn selection_checks_the_suffix_and_publication_stops_on_failure() {
    let input = b"\xbf\x61b\x81\x01\x61a\x02\xff";
    let field = Reader::new(input, Options::default())
        .expect("map")
        .field("b")
        .expect("valid")
        .expect("present");
    assert_eq!(field.bytes(), [0x81, 1]);
    let invalid = b"\xa2\x61b\x01\x61b\x02";
    assert_eq!(
        Reader::new(invalid, strict())
            .expect("fits")
            .field("b")
            .expect_err("duplicate")
            .kind,
        Kind::Duplicate
    );
    let mut out = vec![3];
    assert!(transcode_into(invalid, strict(), strict(), &mut out).is_err());
    assert_eq!(out, [3]);
    let mut calls = 0;
    assert_eq!(
        forward(input, Options::default(), |_| {
            calls += 1;
            if calls == 2 { Err(7) } else { Ok(()) }
        }),
        Err(SendError::Sink(7))
    );
    assert_eq!(calls, 2);
    let result = staged(input, Options::default(), strict(), &mut out, |bytes| {
        assert_eq!(bytes, b"\xa2\x61a\x02\x61b\x81\x01");
        Ok::<_, ()>(())
    });
    assert_eq!(result, Ok(()));
}

#[test]
fn prepared_scratch_recovers_from_disorder_and_refusal() {
    let w = Workspace {
        depth: 2,
        keys: 64,
        slots: 128,
        normalized: 64,
        sorting: 256,
    };
    let mut decoder = Decoder::default();
    let mut encoder = Encoder::default();
    decoder.prepare(w).expect("bounded scratch");
    encoder.prepare(w).expect("bounded scratch");
    let mut bad = vec![0xb8, 33];
    for key in 24..56 {
        bad.extend([24, key, 0]);
    }
    bad.extend([24, 25, 0]);
    assert_eq!(
        decoder.validate(&bad, strict()),
        Err(Error {
            kind: Kind::Duplicate,
            offset: 98
        })
    );
    let item = decoder.validate(&bad[..0], strict());
    assert_eq!(item.expect_err("missing").kind, Kind::Truncated);
    let item = decoder.validate(&[1], strict()).expect("reused");
    let mut out = vec![7];
    assert!(
        encoder
            .encode_into(&[Event::BeginMap(None)], strict(), &mut out)
            .is_err()
    );
    assert_eq!(
        encoder.write(strict(), &mut out, |writer| writer.item(item)),
        Ok(1)
    );
    assert_eq!(out, [7, 1]);
    decoder.release();
    encoder.release();
    assert_eq!(decoder.workspace_bytes() + encoder.workspace_bytes(), 0);
}

#[test]
fn direct_output_retains_only_live_keys_and_stops_on_disorder() {
    let events = [
        Event::BeginMap(Some(2)),
        Event::Unsigned(1),
        Event::Bytes(&[7; 1024]),
        Event::Unsigned(2),
        Event::BeginMap(Some(1)),
        Event::Null,
        Event::Bool(true),
        Event::End,
        Event::End,
    ];
    let expected = thin_rust_cbor::encode(&events, strict()).expect("ordered");
    let mut scratch = Vec::new();
    let mut out = Vec::new();
    let result = Writer::direct(&mut scratch, strict().limits, events, |part| {
        out.extend_from_slice(part);
        Ok::<_, ()>(())
    });
    assert_eq!(result, Ok(()));
    assert_eq!(out, expected);
    let failed = Writer::direct(
        &mut scratch,
        strict().limits,
        [
            Event::BeginMap(Some(2)),
            Event::Unsigned(2),
            Event::Null,
            Event::Unsigned(1),
        ],
        |_| Ok::<_, ()>(()),
    );
    assert_eq!(
        failed,
        Err(SendError::Wire(Error {
            kind: Kind::KeyOrder,
            offset: 3
        }))
    );
}

#[test]
fn replay_charges_the_parent_at_its_actual_offset() {
    let item = Decoder::default()
        .validate(&[0xa1, 1, 2], strict())
        .expect("valid");
    let mut options = strict();
    options.limits.work = 0;
    options.limits.input = 0;
    let mut out = vec![9];
    let mut writer = Writer::new(&mut out, options);
    writer.event(&Event::BeginArray(Some(1))).expect("array");
    let expected = Err(Error {
        kind: Kind::Work,
        offset: 2,
    });
    assert_eq!(writer.item(item), expected);
    assert_eq!(writer.item(item), expected);
    assert_eq!(out, [9]);
}
