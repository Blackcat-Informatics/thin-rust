// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The parameters of SLIP-0039 against the reference vectors that it names.
//!
//! The share values and the master secrets in this file are from `vectors.json` of
//! <https://github.com/trezor/python-shamir-mnemonic> at commit
//! `1525df19df504b1f69b49179140119959f317f24`, SHA-256
//! `13ebecebdd869dd2bc2cdf69e7ce3a158cf106cac76c39d17682b1c6cdabbdc4`. A program for this
//! crate decoded the shares from their words. These data are offered under the license
//! below. The Rust code around them is offered under the licenses above. The package
//! leaves this file out.
//!
//! No valid vector for a secret of 32 bytes has 5000 iterations in a round. The two tests
//! hold the same lengths of password, salt and output at 2500 and at 20,000.

// The license of the data:
//
// Copyright 2019 SatoshiLabs
//
// Permission is hereby granted, free of charge, to any person obtaining a copy of this
// software and associated documentation files (the "Software"), to deal in the Software
// without restriction, including without limitation the rights to use, copy, modify,
// merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
// permit persons to whom the Software is furnished to do so, subject to the following
// conditions:
//
// The above copyright notice and this permission notice shall be included in all copies or
// substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
// INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
// PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
// LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT
// OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
// OTHER DEALINGS IN THE SOFTWARE.

#![forbid(unsafe_code)]

use thin_rust_hex::{HexError, decode_32};
use thin_rust_hmac::{hmac, pbkdf2};

/// The product of two elements of the field that SLIP-0039 shares its secrets over.
fn product(mut a: u8, b: u8) -> u8 {
    let mut sum = 0;
    for bit in 0..8 {
        if b >> bit & 1 == 1 {
            sum ^= a;
        }
        a = a << 1 ^ if a >> 7 == 1 { 0x1b } else { 0 };
    }
    sum
}

/// The decryption of SLIP-0039 for a secret of 32 bytes and an extendable backup:
/// four rounds with a password of one round byte and the passphrase, a salt of
/// 16 bytes and an output of 16 bytes.
fn decrypt(secret: [u8; 32], iterations: u32) -> [u8; 32] {
    let (left, right) = secret.split_at(16);
    let (mut left, mut right) = (left.to_vec(), right.to_vec());
    for round in [3, 2, 1, 0] {
        let password = [&[round], b"TREZOR".as_slice()].concat();
        let mut key = [0; 16];
        assert_eq!(pbkdf2(&password, &right, iterations, &mut key), Ok(()));
        for (byte, key) in left.iter_mut().zip(key) {
            *byte ^= key;
        }
        (left, right) = (right, left);
    }
    let mut out = [0; 32];
    out[..16].copy_from_slice(&right);
    out[16..].copy_from_slice(&left);
    out
}

/// Reference vector 45 has two shares, which give the encrypted secret and the digest
/// share. The first 4 bytes of the latter are those of the HMAC under its other
/// 28 bytes, and 4 rounds of 2500 iterations give the master secret.
#[test]
fn the_share_digest_and_the_encryption_of_slip_0039_hold() -> Result<(), HexError> {
    // Values at the member indexes 2 and 0.
    let two = decode_32("daef18f6bfd2792749905e41a402dae0365bc2434e455226096a99f941d203bf")?;
    let zero = decode_32("b4290e56271e919a44596794aef75071b07536ee113e1529299a08b19190ed81")?;
    // The line through both points, where 0x8d is the inverse of the distance 2.
    let at = |x: u8| -> [u8; 32] {
        let (of_two, of_zero) = (product(x, 0x8d), product(x ^ 2, 0x8d));
        core::array::from_fn(|k| product(two[k], of_two) ^ product(zero[k], of_zero))
    };
    let (secret, digest) = (at(255), at(254));
    assert_eq!(hmac(&digest[4..], &secret)[..4], digest[..4]);
    assert_eq!(
        decrypt(secret, 2500),
        decode_32("8dc652d6d6cd370d8c963141f6d79ba440300f25c467302c1d966bff8f62300d")?
    );
    Ok(())
}

/// Reference vector 44 has one share, which is the encrypted secret, with 4 rounds of
/// 20,000 iterations.
#[test]
fn the_encryption_of_slip_0039_holds_at_a_higher_count() -> Result<(), HexError> {
    let secret = decode_32("6b6b8928127943557885034b146d4dcecade143e9fe23eb43c85b9be2c3d50a2")?;
    assert_eq!(
        decrypt(secret, 20_000),
        decode_32("8340611602fe91af634a5f4608377b5235fa2d757c51d720c0c7656249a3035f")?
    );
    Ok(())
}
