// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The vectors of the Cryptographic Algorithm Validation Program of NIST and
//! the cases of Project Wycheproof for P-384 with SHA-384 and P-521 with
//! SHA-512.
//!
//! The values are data under terms of their own, stated below. A program for
//! this crate took them from their files: it writes each point in the
//! uncompressed form and joins the two integers of each CAVP signature at the
//! width of the curve. The Rust code around them is offered under the licenses
//! above. The package leaves this directory out.
//!
//! CAVP: the sections `[P-384,SHA-384]` and `[P-521,SHA-512]` of `SigVer.rsp`
//! and the sections `[P-384]` and `[P-521]` of `PKV.rsp` in
//! `186-4ecdsatestvectors.zip`,
//! <https://csrc.nist.gov/Projects/cryptographic-algorithm-validation-program/digital-signatures>,
//! SHA-256 `fe47cc92b4cee418236125c9ffbcd9bb01c8c34e74a4ba195d954bcb72824752`.
//!
//! Wycheproof: `testvectors_v1/ecdsa_secp384r1_sha384_test.json` and
//! `testvectors_v1/ecdsa_secp521r1_sha512_test.json` of
//! <https://github.com/C2SP/wycheproof> at commit
//! `cb2308fa39a7451e03405ef4796d62dc9924d82d`, which the repository offers
//! under the Apache License 2.0. Every case of both files is here.

// The terms of the CAVP values, as NIST states them for its data:
//
// NIST-developed software is provided by NIST as a public service. You may use, copy, and
// distribute copies of the software in any medium, provided that you keep intact this entire
// notice. You may improve, modify, and create derivative works of the software or any portion
// of the software, and you may copy and distribute such modifications or works. Modified works
// should carry a notice stating that you changed the software and should note the date and
// nature of any such change. Please explicitly acknowledge the National Institute of Standards
// and Technology as the source of the software.
//
// NIST-developed software is expressly provided "AS IS." NIST MAKES NO WARRANTY OF ANY KIND,
// EXPRESS, IMPLIED, IN FACT, OR ARISING BY OPERATION OF LAW, INCLUDING, WITHOUT LIMITATION,
// THE IMPLIED WARRANTY OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE,
// NON-INFRINGEMENT, AND DATA ACCURACY.
//
// The terms of the Wycheproof files: the Apache License, Version 2.0,
// https://www.apache.org/licenses/LICENSE-2.0

#![forbid(unsafe_code)]

use thin_rust_ecdsa::{p384, p521};
use thin_rust_hex::decode;

mod cavp;
mod wycheproof_p384;
mod wycheproof_p521;

/// One case of Wycheproof: its number, the message, the signature in DER and
/// whether it is valid.
type Case = (u32, &'static str, &'static str, bool);

/// Declares the three checks of one curve.
macro_rules! checks {
    ($curve:ident, $width:literal, $sig_ver:ident, $pkv:ident, $data:ident, $names:ident) => {
        mod $names {
            use super::*;

            /// Each case of `SigVer`: the message, the key, the signature and
            /// whether it passes.
            #[test]
            fn the_verification_vectors_of_cavp_hold() {
                for (number, (message, public, signature, passes)) in (1..).zip(cavp::$sig_ver) {
                    let signature: [u8; 2 * $width] =
                        decode(signature).unwrap().try_into().unwrap();
                    let result = $curve::VerifyingKey::from_uncompressed(&decode(public).unwrap())
                        .ok()
                        .map(|key| {
                            key.verify(
                                &decode(message).unwrap(),
                                &$curve::Signature::from_bytes(&signature),
                            )
                        });
                    assert_eq!(result == Some(Ok(())), passes, "case {number}");
                }
            }

            /// Each case of `PKV`: a point is a key only if its coordinates
            /// are in range and it is on the curve.
            #[test]
            fn the_key_vectors_of_cavp_hold() {
                for (number, (public, passes)) in (1..).zip(cavp::$pkv) {
                    let key = $curve::VerifyingKey::from_uncompressed(&decode(public).unwrap());
                    assert_eq!(key.is_ok(), passes, "case {number}");
                }
            }

            /// Each case of Wycheproof: a signature in DER is valid or not.
            #[test]
            fn the_cases_of_wycheproof_hold() {
                let mut cases = 0;
                for (public, tests) in $data::GROUPS {
                    let key =
                        $curve::VerifyingKey::from_uncompressed(&decode(public).unwrap()).unwrap();
                    for (number, message, signature, valid) in *tests {
                        let result = $curve::Signature::from_der(&decode(signature).unwrap())
                            .and_then(|signature| {
                                key.verify(&decode(message).unwrap(), &signature)
                            });
                        assert_eq!(result.is_ok(), *valid, "case {number}: {result:?}");
                        cases += 1;
                    }
                }
                assert!(cases > 500, "{cases} cases");
            }
        }
    };
}

checks!(p384, 48, SIG_VER_P384, PKV_P384, wycheproof_p384, on_p384);
checks!(p521, 66, SIG_VER_P521, PKV_P521, wycheproof_p521, on_p521);
