// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Verification of ECDSA with SHA-512 over P-521, which is also called
//! secp521r1. The module signs nothing.
//!
//! An integer of this curve has 521 bits and takes 66 bytes.
//!
//! ```
//! use thin_rust_ecdsa::p521::{Signature, VerifyingKey};
//!
//! let mut point = [0; 133];
//! point[0] = 4;
//! assert!(VerifyingKey::from_uncompressed(&point).is_err());
//! assert!(Signature::from_der(&[0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01]).is_ok());
//! ```

// The constants are those of SEC 2, section 2.6.1, and SP 800-186, section
// 3.2.1.5, as printed there.

use crate::limbs::BITS;
use crate::wide::Curve;
use crate::wide_api::wide_types;

/// The limbs of 576 bits, the whole limbs that hold 521 bits on each target.
const N: usize = 576 / BITS;

#[cfg_attr(
    not(target_pointer_width = "64"),
    expect(
        long_running_const_eval,
        reason = "with limbs of 32 bits the table of the base point takes more steps than the lint allows"
    )
)]
pub(crate) static CURVE: Curve<N> = Curve::new(
    "01FF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF \
     FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF",
    "01FF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFA \
     51868783 BF2F966B 7FCC0148 F709A5D0 3BB5C9B8 899C47AE BB6FB71E 91386409",
    "0051 953EB961 8E1C9A1F 929A21A0 B68540EE A2DA725B 99B315F3 B8B48991 8EF109E1 \
     56193951 EC7E937B 1652C0BD 3BB1BF07 3573DF88 3D2C34F1 EF451FD4 6B503F00",
    "00C6 858E06B7 0404E9CD 9E3ECB66 2395B442 9C648139 053FB521 F828AF60 6B4D3DBA \
     A14B5E77 EFE75928 FE1DC127 A2FFA8DE 3348B3C1 856A429B F97E7E31 C2E5BD66",
    "0118 39296A78 9A3BC004 5C8A5FB4 2C7D1BD9 98F54449 579B4468 17AFBD17 273E662C \
     97EE7299 5EF42640 C550B901 3FAD0761 353C7086 A272C240 88BE9476 9FD16650",
    66,
);

wide_types!(66, Sha512, 64);
