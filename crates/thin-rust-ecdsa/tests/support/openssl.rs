// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One key and one signature for each of P-384 and P-521 that OpenSSL 4.1.1
//! made as a black box, in hexadecimal digits. `openssl ecparam -genkey` made
//! each key, `openssl ec -text` printed its point and `openssl dgst -sha384
//! -sign` or `-sha512 -sign` signed the nine bytes `a message`. Each signature
//! is in DER, and the `s` of each is above half the order.

/// The point of the P-384 key, in the uncompressed form.
pub(crate) const P384_KEY: &str = "042d7f02edb5a3ed94bff63e2dbddc6faa06991fbe5020cb7384afae0af1738116eaa584d85a1530c1bfc82fc0d4df06a49e7b1ad69edc236f00556fe7441fe475a7723464ee8cd346fbb83a676501620abf209ec3f00b9ee9552cf654b4d5d20e";

/// The signature of the P-384 key.
pub(crate) const P384_SIGNATURE: &str = "30660231008f319ccfd557f64b8da2386e90780a586bfd54ceebce4afd1a3b0af55cc7f747cb6d95e10bed134b9fc687bab0744db5023100bb955c5b147759e54a1e826af58698d75c474953ee0833b11ce86f1168059da0d731d2270bed592a8b3ed0a2ba38bc68";

/// The point of the P-521 key, in the uncompressed form.
pub(crate) const P521_KEY: &str = "0400a2d0442ea1271a66e0a6710311e5442f72bef2e0a086262dbfc40dc929e056c810c12e5834c1531dab3a1e1a529a8e6946bbff3fad2c527b544c6e14c073d82e3c00b81753360acb500e24627a74f5e3b76f54458eb0a40ba988a7bf0b53471c63858de0df6e8308096a528184758c2f66e873a39c9e27d2a750072ffe25a135219029";

/// The signature of the P-521 key.
pub(crate) const P521_SIGNATURE: &str = "308188024201fbdf6c7168fec2debcc6c4698405fcdd6adc4427f8f7f38eae5b0b020be403df723a41519fbbe62bfa6efc1378f7d2f19718555152851eaac07f192f392a47eecb024201e37d3728a899577b434c50ec9506789414d39ec710c5774c5d1bb6cac6fafa9c0a8505df15be21f2ffaa830cbe467f708a52b9ca30af30e6b37e83fb5890af8eff";
