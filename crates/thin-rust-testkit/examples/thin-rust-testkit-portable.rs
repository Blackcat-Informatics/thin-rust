// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Record the answers of a conversion over seeded input, replay them, and see
//! a changed answer and a changed file refused.
//!
//! No item here asks the host for anything, so the program also runs in a
//! WebAssembly instance without imports.

#![forbid(unsafe_code)]

use thin_rust_testkit::exact::Rational;
use thin_rust_testkit::rng::SplitMix64;
use thin_rust_testkit::vectors::{Recorder, VectorError, VerifiedVectors};

/// Numerals with four decimals. The seed alone decides them.
fn numerals(seed: u64) -> Vec<String> {
    let mut stream = SplitMix64::new(seed);
    (0..64)
        .map(|_| {
            let digits = stream.next_u64() % 100_000_000;
            format!("{}.{:04}", digits / 10_000, digits % 10_000)
        })
        .collect()
}

/// The bits of the closest `f64`, from integer arithmetic alone.
fn exact_bits(numeral: &str) -> Option<String> {
    Rational::parse(numeral).map(|value| format!("{:016x}", value.to_f64().to_bits()))
}

/// The answer under test: the parser of the standard library.
fn parsed_bits(numeral: &str) -> Option<String> {
    let value: f64 = numeral.parse().ok()?;
    Some(format!("{:016x}", value.to_bits()))
}

fn main() -> Result<(), VectorError> {
    use thin_rust_sha2::Sha256;
    let record = [0x5a; 65];
    thin_rust_testkit::check_splits(&record, &Sha256::digest(&record), |a, b| {
        let mut hash = Sha256::new();
        hash.update(a);
        hash.update(b);
        hash.finalize()
    });
    let document = r#"{"items":[-0.0E+07,"\ud83d\udc08"]}"#;
    let pretty = "{\n  \"items\": [\n    -0.0E+07,\n    \"🐈\"\n  ]\n}";
    thin_rust_testkit::assert_json_snapshot!(inline @pretty, document);
    thin_rust_testkit::assert_json_snapshot!(
        inline @document, document, thin_rust_testkit::snapshot::json::Options::exact()
    );
    let inputs = numerals(7);
    assert_eq!(inputs, numerals(7));
    assert_ne!(inputs, numerals(8));

    let mut recorder = Recorder::default();
    recorder.comment("The closest f64 of each numeral.")?;
    for input in &inputs {
        let answer = exact_bits(input).unwrap_or_default();
        recorder.record(&[input.as_str(), &answer])?;
    }
    let file = recorder.render();

    let checked = VerifiedVectors::parse(&file)?;
    assert!(checked.records().all(|record| record.fields().count() == 2));
    let vectors = checked.into_compact();
    assert_eq!(
        vectors.get(63).map(|row| row.fields[0]),
        Some(inputs[63].as_str())
    );
    let replayed = vectors.replay(1, |fields| vec![parsed_bits(fields[0]).unwrap_or_default()]);
    assert_eq!(replayed.ok(), Some(64));

    // An implementation that drops the last digit gives other answers.
    let wrong = vectors.replay(1, |fields| {
        let short = fields[0].trim_end_matches(|digit: char| digit.is_ascii_digit());
        vec![parsed_bits(&format!("{short}0")).unwrap_or_default()]
    });
    assert!(wrong.is_err());

    // One changed answer in the file no longer matches its digest.
    let edited = file.replacen(&inputs[0], "0.0001", 1);
    assert!(matches!(
        VerifiedVectors::parse(&edited),
        Err(VectorError::DigestMismatch { .. })
    ));
    Ok(())
}
