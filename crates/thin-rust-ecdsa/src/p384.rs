// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Verification of ECDSA with SHA-384 over P-384, which is also called
//! secp384r1. The module signs nothing.
//!
//! ```
//! use thin_rust_ecdsa::p384::{Signature, VerifyingKey};
//!
//! let mut point = [0; 97];
//! point[0] = 4;
//! assert!(VerifyingKey::from_uncompressed(&point).is_err());
//! assert!(Signature::from_der(&[0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01]).is_ok());
//! ```

// The constants are those of SEC 2, section 2.5.1, and SP 800-186, section
// 3.2.1.4, as printed there.

use crate::limbs::BITS;
use crate::wide::Curve;
use crate::wide_api::wide_types;

/// The limbs of 384 bits.
const N: usize = 384 / BITS;

pub(crate) static CURVE: Curve<N> = Curve::new(
    "FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFE \
     FFFFFFFF 00000000 00000000 FFFFFFFF",
    "FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF C7634D81 F4372DDF \
     581A0DB2 48B0A77A ECEC196A CCC52973",
    "B3312FA7 E23EE7E4 988E056B E3F82D19 181D9C6E FE814112 0314088F 5013875A \
     C656398D 8A2ED19D 2A85C8ED D3EC2AEF",
    "AA87CA22 BE8B0537 8EB1C71E F320AD74 6E1D3B62 8BA79B98 59F741E0 82542A38 \
     5502F25D BF55296C 3A545E38 72760AB7",
    "3617DE4A 96262C6F 5D9E98BF 9292DC29 F8F41DBD 289A147C E9DA3113 B5F0B8C0 \
     0A60B1CE 1D7E819D 7A431D7C 90EA0E5F",
    48,
);

wide_types!(48, Sha384, 48);
