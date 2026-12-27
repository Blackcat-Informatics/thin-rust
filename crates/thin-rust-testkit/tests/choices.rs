// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A recorded choice sequence gives its values again.

#![forbid(unsafe_code)]
#![expect(clippy::expect_used, reason = "a case fails by a panic")]

use thin_rust_testkit::prop::Choices;

fn a_recorded_sequence_replays_from_its_bytes() {
    let mut random = Choices::random(99);
    let drawn: Vec<u64> = [0, 1, 7, 300, 70_000, u64::MAX]
        .iter()
        .map(|&max| random.draw(max).expect("draws"))
        .collect();
    let mut replay = Choices::from_bytes(&random.to_bytes());
    let replayed: Vec<u64> = [0, 1, 7, 300, 70_000, u64::MAX]
        .iter()
        .map(|&max| replay.draw(max).expect("draws"))
        .collect();
    assert_eq!(drawn, replayed);
    assert_eq!(replay.to_bytes(), random.to_bytes());
    let mut digits = String::from("draws ");
    random.write_hex(&mut digits);
    assert_eq!(digits, "draws 0003012b000ca834af27f3d7a89660");
    assert_eq!(replay.to_hex(), "0003012b000ca834af27f3d7a89660");
    // Exhausted replays answer 0.
    assert_eq!(replay.draw(1_000), Ok(0));
}

thin_rust_testkit::harness_main!(a_recorded_sequence_replays_from_its_bytes,);
