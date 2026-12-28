// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Verify a frozen compressed record and a refusal on native hosts and WebAssembly.
#![forbid(unsafe_code)]
use thin_rust_zstd::{
    Backend, DecodeLimits, EncoderOptions, ErrorKind, Profile, compress, decompress,
};
fn main() {
    let plain = b"red fox jumps ".repeat(12);
    let fixed = [
        40, 181, 47, 253, 36, 168, 173, 0, 0, 112, 114, 101, 100, 32, 102, 111, 120, 32, 106, 117,
        109, 112, 115, 32, 1, 0, 151, 160, 166, 18, 159, 179, 32, 224,
    ];
    for backend in Backend::available() {
        let opts = EncoderOptions {
            backend: Some(backend),
            profile: Profile::StableV1,
            ..EncoderOptions::default()
        };
        assert_eq!(compress(&plain, opts).as_deref(), Ok(fixed.as_slice()));
    }
    assert_eq!(decompress(&fixed, DecodeLimits::http(168)), Ok(plain));
    assert_eq!(
        decompress(&fixed, DecodeLimits::http(167)).map_err(|e| e.kind),
        Err(ErrorKind::Output(167))
    );
}
