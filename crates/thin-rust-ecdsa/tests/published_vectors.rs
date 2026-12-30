// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic signatures of RFC 6979, appendix A.2.5, and the values for
//! secp256k1 that OpenSSL gives.
//!
//! The RFC has no vector for secp256k1. The values of that curve were computed
//! with OpenSSL 4.1.1: the public key of each private key, and its
//! deterministic signature of each message, `openssl pkeyutl -sign -rawin
//! -digest sha256 -pkeyopt nonce-type:1`, with `s` then taken to the lower of
//! `s` and `n − s`.

#![forbid(unsafe_code)]

use thin_rust_ecdsa::{p256, secp256k1};

mod support;
use support::hex;

/// The key pair of the section, and its two signatures with SHA-256. Both
/// values of `s` of the RFC are accepted by `verify_any_s`, and the signer gives
/// the lower one.
#[test]
fn the_vectors_of_rfc_6979_for_p256_hold() {
    let key = p256::SigningKey::from_bytes(&hex(
        "C9AFA9D845BA75166B5C215767B1D6934E50C3DB36E89B127B8A622B120F6721",
    ))
    .unwrap();
    // `U_y` is odd.
    let public: [u8; 33] =
        hex("0360FED4BA255A9D31C961EB74C6356D68C049B8923B61FA6CE669622E60F29FB6");
    assert_eq!(key.verifying_key().to_bytes(), public);
    let public = p256::VerifyingKey::from_bytes(&public).unwrap();
    assert_eq!(public, key.verifying_key());

    // The order less `s` of "sample", which lies above half the order.
    for (message, published, lower) in [
        (
            &b"sample"[..],
            "EFD48B2AACB6A8FD1140DD9CD45E81D69D2C877B56AAF991C34D0EA84EAF3716\
             F7CB1C942D657C41D436C7A1B6E29F65F3E900DBB9AFF4064DC4AB2F843ACDA8",
            "EFD48B2AACB6A8FD1140DD9CD45E81D69D2C877B56AAF991C34D0EA84EAF3716\
             0834E36AD29A83BF2BC9385E491D6099C8FDF9D1ED67AA7EA5F51F93782857A9",
        ),
        (
            b"test",
            "F1ABB023518351CD71D881567B1EA663ED3EFCF6C5132B354F28D3B0B7D38367\
             019F4113742A2B14BD25926B49C649155F267E60D3814B4C0CC84250E46F0083",
            "F1ABB023518351CD71D881567B1EA663ED3EFCF6C5132B354F28D3B0B7D38367\
             019F4113742A2B14BD25926B49C649155F267E60D3814B4C0CC84250E46F0083",
        ),
    ] {
        let published = p256::Signature::from_bytes(&hex(published));
        let lower = p256::Signature::from_bytes(&hex(lower));
        assert_eq!(key.sign(message), lower);
        assert_eq!(public.verify(message, &lower), Ok(()));
        assert_eq!(public.verify_any_s(message, &lower), Ok(()));
        assert_eq!(public.verify_any_s(message, &published), Ok(()));
    }
}

#[test]
fn the_values_of_openssl_for_secp256k1_hold() {
    for (key, public, message, signature) in SECP256K1 {
        let key = secp256k1::SigningKey::from_bytes(&hex(key)).unwrap();
        let public: [u8; 33] = hex(public);
        assert_eq!(key.verifying_key().to_bytes(), public);
        let signature = secp256k1::Signature::from_bytes(&hex(signature));
        assert_eq!(key.sign(message.as_bytes()), signature);
        let public = secp256k1::VerifyingKey::from_bytes(&public).unwrap();
        assert_eq!(public.verify(message.as_bytes(), &signature), Ok(()));
    }
}

/// The point `U` of RFC 6979, appendix A.2.5, and the base point of SEC 2,
/// section 2.4.1, whose multiple by `n − 1` has the other `y`.
#[test]
fn the_coordinates_of_published_points_hold() {
    let x = hex("60FED4BA255A9D31C961EB74C6356D68C049B8923B61FA6CE669622E60F29FB6");
    let y = hex("7903FE1008B8BC99A41AE9E95628BC64F2F1B20C2D7E9F5177A3C294D4462299");
    let private = hex("C9AFA9D845BA75166B5C215767B1D6934E50C3DB36E89B127B8A622B120F6721");
    let derived = p256::SigningKey::from_bytes(&private)
        .unwrap()
        .verifying_key();
    assert_eq!(derived.coordinates(), (x, y));
    let parsed = p256::VerifyingKey::from_bytes(&derived.to_bytes()).unwrap();
    assert_eq!(parsed.coordinates(), (x, y));

    let x = "79BE667EF9DCBBAC55A06295CE870B07029BFCDB2DCE28D959F2815B16F81798";
    for (prefix, y) in [
        (
            "02",
            "483ADA7726A3C4655DA4FBFC0E1108A8FD17B448A68554199C47D08FFB10D4B8",
        ),
        (
            "03",
            "B7C52588D95C3B9AA25B0403F1EEF75702E84BB7597AABE663B82F6F04EF2777",
        ),
    ] {
        let public =
            secp256k1::VerifyingKey::from_bytes(&hex::<33>(&format!("{prefix}{x}"))).unwrap();
        assert_eq!(public.coordinates(), (hex(x), hex(y)));
    }
}

/// The private key, the compressed public key, the message and the signature.
const SECP256K1: [(&str, &str, &str, &str); 8] = [
    (
        "0000000000000000000000000000000000000000000000000000000000000001",
        "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
        "sample",
        "58db657bcd631038bea07b4941172f0167aca98f12b55e3176bd1c35435d65013a78e73d8ff8ab554e13c10f6390d81a882f91945d6275493882676170b53a57",
    ),
    (
        "0000000000000000000000000000000000000000000000000000000000000001",
        "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
        "test",
        "98df3aaed18d1299109e9732e3015f7e68e5d1fdead6924809b410d970a3b0ce3ef15987c6592379baad6392586a382d63952572632fcd951ae75e7471c144c6",
    ),
    (
        "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364140",
        "0379be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
        "sample",
        "cc7c4b3ead174e1dcc27848877adb23e41df74e365f5a8ac7106b930e061f0d227916deb83f42167970ab2efab2787323875d5e7fbb033dc1950ec2f4869fdba",
    ),
    (
        "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364140",
        "0379be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
        "test",
        "65b79d53819915fe61f7f57d82134a73386e3f7fd0c791232f26fc1b942991e1093a2c182134be3c4f39ac1f06ada089fcfcdd5d50f116bcfdc9e5e76e22a026",
    ),
    (
        "cbe26e9bc93f84a2e5a85380664b22c2460c758aabd4a8af2e4da085fe7c07bd",
        "037de3a9ab557dd2d2d39e44b622f8b6523c42c0962e00e9145436b2a593cbee46",
        "sample",
        "23bbad7cb08c13d4f63b202d0a96c927aab8c386d673ebbfddad6a807432bc50466709ca2dc4fed124808ebb00ced7c23300d471d139785388c564291f4110ca",
    ),
    (
        "cbe26e9bc93f84a2e5a85380664b22c2460c758aabd4a8af2e4da085fe7c07bd",
        "037de3a9ab557dd2d2d39e44b622f8b6523c42c0962e00e9145436b2a593cbee46",
        "test",
        "fafdfc63f9c399a0913cd2aaaee830ec07b79af9aaa8b2e7a1e1b56031e1e7992a8014e5f75c21214fa458aa999d1e8e0c8d4af8123d8550944f0437c1ff66dc",
    ),
    (
        "2f12c0dcbf1c8c2842d66a43c2e621a1c3e4e01c279886c29366252434775d9b",
        "02f8f679f9771060fe5e1a674526a0934d1f2cb473276a8614479aab4fc8672d90",
        "sample",
        "ceb779a6cc7467e69a7fc4874d777996e647aea5a555b83a7579adbdb41a471439f316d5e786aec40e8c72416cc4726f49ab9807212c79fc631b5446bdbbe9c5",
    ),
    (
        "2f12c0dcbf1c8c2842d66a43c2e621a1c3e4e01c279886c29366252434775d9b",
        "02f8f679f9771060fe5e1a674526a0934d1f2cb473276a8614479aab4fc8672d90",
        "test",
        "6205b5cfe6b6db333e9b4f738008cc5399c370b286d7e3c321736d6f483f2b89242147bac756859d69c781e972f47c1b31f254bc99f7c222d309e7963d9d593d",
    ),
];
