// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! ECDSA with SHA-256 over P-256, which is also called secp256r1 and prime256v1.
//!
//! ```
//! use thin_rust_ecdsa::p256::{SigningKey, VerifyingKey};
//!
//! let key = SigningKey::from_bytes(&[7; 32])?;
//! let signature = key.sign(b"a commit");
//! let public = VerifyingKey::from_bytes(&key.verifying_key().to_bytes())?;
//! assert!(public.verify(b"a commit", &signature).is_ok());
//! assert!(public.verify(b"another", &signature).is_err());
//! # Ok::<(), thin_rust_ecdsa::KeyError>(())
//! ```

// The constants are those of SEC 2, section 2.4.2, and SP 800-186, section
// 3.2.1.3, as printed there.

use crate::api::curve_types;
use crate::curve::{Curve, Endomorphism};
use crate::limbs::from_hex;
use crate::modular::{Element, Modulus};
use crate::table::{self, Comb, Odd};

/// The prime of the field.
#[derive(Clone, Copy)]
pub(crate) struct Field;

impl Modulus for Field {
    const M: crate::limbs::Limbs =
        from_hex("FFFFFFFF 00000001 00000000 00000000 00000000 FFFFFFFF FFFFFFFF FFFFFFFF");
    const FOLD: bool = false;
}

/// The order of the group.
#[derive(Clone, Copy)]
pub(crate) struct Order;

impl Modulus for Order {
    const M: crate::limbs::Limbs =
        from_hex("FFFFFFFF 00000000 FFFFFFFF FFFFFFFF BCE6FAAD A7179E84 F3B9CAC2 FC632551");
    const FOLD: bool = false;
}

#[derive(Clone, Copy)]
pub(crate) struct P256;

#[cfg_attr(
    not(target_pointer_width = "64"),
    expect(
        long_running_const_eval,
        reason = "with limbs of 32 bits the 256 points take more steps than the lint allows"
    )
)]
static COMB: Comb<P256> = table::comb::<P256>();
static ODD: Odd<P256> = table::odd::<P256>();

impl Curve for P256 {
    type Field = Field;
    type Order = Order;
    const A_IS_MINUS_THREE: bool = true;
    const B: Element<Field> = Element::new(&from_hex(
        "5AC635D8 AA3A93E7 B3EBBD55 769886BC 651D06B0 CC53B0F6 3BCE3C3E 27D2604B",
    ));
    const G: Affine<Self> = Affine {
        x: Element::new(&from_hex(
            "6B17D1F2 E12C4247 F8BCE6E5 63A440F2 77037D81 2DEB33A0 F4A13945 D898C296",
        )),
        y: Element::new(&from_hex(
            "4FE342E2 FE1A7F9B 8EE7EB4A 7C0F9E16 2BCE3357 6B315ECE CBB64068 37BF51F5",
        )),
    };
    const COMB: &'static Comb<Self> = &COMB;
    const ODD: &'static Odd<Self> = &ODD;
    const ENDOMORPHISM: Option<Endomorphism<Self>> = None;
}

curve_types!(P256, "p256");
