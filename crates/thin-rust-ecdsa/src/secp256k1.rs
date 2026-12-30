// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! ECDSA with SHA-256 over secp256k1.
//!
//! ```
//! use thin_rust_ecdsa::secp256k1::{SigningKey, VerifyingKey};
//!
//! let key = SigningKey::from_bytes(&[7; 32])?;
//! let signature = key.sign(b"a commit");
//! let public = VerifyingKey::from_bytes(&key.verifying_key().to_bytes())?;
//! assert!(public.verify(b"a commit", &signature).is_ok());
//! assert!(public.verify(b"another", &signature).is_err());
//! # Ok::<(), thin_rust_ecdsa::KeyError>(())
//! ```

// The domain constants are those of SEC 2, section 2.4.1, as printed there. The
// constants of the endomorphism follow from them: `λ³ = 1` modulo the order,
// `β³ = 1` modulo the prime, `λ·G = (β·x, y)`, and the four others from the
// short vectors that the extended Euclidean algorithm gives for the order and
// `λ`. A test checks each.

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
        from_hex("FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFE FFFFFC2F");
    const FOLD: bool = true;
}

/// The order of the group.
#[derive(Clone, Copy)]
pub(crate) struct Order;

impl Modulus for Order {
    const M: crate::limbs::Limbs =
        from_hex("FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFE BAAEDCE6 AF48A03B BFD25E8C D0364141");
    const FOLD: bool = false;
}

#[derive(Clone, Copy)]
pub(crate) struct Secp256k1;

#[cfg_attr(
    not(target_pointer_width = "64"),
    expect(
        long_running_const_eval,
        reason = "with limbs of 32 bits the 256 points take more steps than the lint allows"
    )
)]
static COMB: Comb<Secp256k1> = table::comb::<Secp256k1>();
static ODD: Odd<Secp256k1> = table::odd::<Secp256k1>();

impl Curve for Secp256k1 {
    type Field = Field;
    type Order = Order;
    const A_IS_MINUS_THREE: bool = false;
    const B: Element<Field> = Element::new(&from_hex(
        "00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000007",
    ));
    const G: Affine<Self> = Affine {
        x: Element::new(&from_hex(
            "79BE667E F9DCBBAC 55A06295 CE870B07 029BFCDB 2DCE28D9 59F2815B 16F81798",
        )),
        y: Element::new(&from_hex(
            "483ADA77 26A3C465 5DA4FBFC 0E1108A8 FD17B448 A6855419 9C47D08F FB10D4B8",
        )),
    };
    const COMB: &'static Comb<Self> = &COMB;
    const ODD: &'static Odd<Self> = &ODD;
    const ENDOMORPHISM: Option<Endomorphism<Self>> = Some(Endomorphism {
        beta: Element::new(&from_hex(
            "851695D4 9A83F8EF 919BB861 53CBCB16 630FB68A ED0A766A 3EC693D6 8E6AFA40",
        )),
        lambda: Element::new(&from_hex(
            "AC9C52B3 3FA3CF1F 5AD9E3FD 77ED9BA4 A880B9FC 8EC739C2 E0CFC810 B51283CE",
        )),
        minus_b1: Element::new(&from_hex(
            "00000000 00000000 00000000 00000000 3086D221 A7D46BCD E86C90E4 9284EB15",
        )),
        minus_b2: Element::new(&from_hex(
            "FFFFFFFF FFFFFFFF FFFFFFFF FFFFFFFD A5E48BEF 0665AC45 68114DFF 32F17169",
        )),
        g1: from_hex("8A65287B D47179FB 2BE08846 CEA267EC AFDE4960 87EEE8A2 FF026AA4 685017D1"),
        g2: from_hex("18436910 D3EA35E6 F4364872 4942758A 9ED5450A 38F4653F F449904D 22EDD818"),
    });
}

curve_types!(Secp256k1, "secp256k1");
