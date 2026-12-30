// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The vectors of the Cryptographic Algorithm Validation Program of NIST for
//! P-256 with SHA-256, and the interoperability files of the AT Protocol.
//!
//! The values are data under terms of their own, stated below. A program for
//! this crate took them from their files: the points are written in the
//! compressed form and the AT Protocol values are decoded from base64, base58
//! and `did:key`. The Rust code around them is offered under the licenses above.
//! The package leaves this file out.
//!
//! CAVP: the sections `[P-256,SHA-256]` of `SigVer.rsp` and `SigGen.txt` in
//! `186-4ecdsatestvectors.zip`,
//! <https://csrc.nist.gov/Projects/cryptographic-algorithm-validation-program/digital-signatures>,
//! SHA-256 `fe47cc92b4cee418236125c9ffbcd9bb01c8c34e74a4ba195d954bcb72824752`.
//!
//! AT Protocol: `crypto/signature-fixtures.json`, `crypto/w3c_didkey_P256.json`
//! and `crypto/w3c_didkey_K256.json` of
//! <https://github.com/bluesky-social/atproto-interop-tests> at commit
//! `056e5741bb330757205d6b16db5266fffcae937b`, which the repository offers under
//! CC0 1.0 Universal. The two fixtures with a signature in DER are left out,
//! since the signature type holds 64 bytes.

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
// The terms of the AT Protocol files: CC0 1.0 Universal,
// https://creativecommons.org/publicdomain/zero/1.0/legalcode

#![forbid(unsafe_code)]

use thin_rust_ecdsa::{VerifyError, p256, secp256k1};
use thin_rust_hex::decode_to_slice;

fn bytes(text: &str) -> Vec<u8> {
    let mut out = vec![0; text.len() / 2];
    assert_eq!(decode_to_slice(text, &mut out), Ok(out.len()));
    out
}

fn hex<const N: usize>(text: &str) -> [u8; N] {
    let mut out = [0; N];
    match decode_to_slice(text, &mut out) {
        Ok(written) if written == N => out,
        other => panic!("expected {N} bytes, got {other:?}"),
    }
}

/// Each case of `SigVer`: the message, the key, the signature and whether it
/// passes. The values of `s` lie in both halves.
#[test]
fn the_verification_vectors_of_cavp_hold() {
    for (number, (message, public, signature, passes)) in (1..).zip(SIG_VER) {
        let public = p256::VerifyingKey::from_bytes(&bytes(public)).unwrap();
        let signature = p256::Signature::from_bytes(&hex(signature));
        let result = public.verify_any_s(&bytes(message), &signature);
        assert_eq!(result.is_ok(), passes, "case {number}");
    }
}

/// Each case of `SigGen`, made with a random nonce: the public key of its
/// private key, and its signature.
#[test]
fn the_signature_vectors_of_cavp_hold() {
    for (private, public, message, signature) in SIG_GEN {
        let key = p256::SigningKey::from_bytes(&hex(private)).unwrap();
        assert_eq!(key.verifying_key().to_bytes()[..], bytes(public)[..]);
        let signature = p256::Signature::from_bytes(&hex(signature));
        let result = key
            .verifying_key()
            .verify_any_s(&bytes(message), &signature);
        assert_eq!(result, Ok(()));
    }
}

/// The signature fixtures and the `did:key` fixtures of the AT Protocol for P-256.
#[test]
fn the_fixtures_of_the_at_protocol_hold_for_p256() {
    for (public, message, signature, expected) in [
        (
            "033a8273eece6b0d82e95c3506617db5000e14ff0023325d0bb0274918bc6a6cdc",
            "a16568656c6c6f65776f726c64",
            "daf64db06dd42afbcefc20e5addbf2651212385ca58a7061d09ba973a29c5a82561311e9b427ddb8f95e0db1b7ae4a376199e7f4bc34223a62c5599ec490de82",
            Ok(()),
        ),
        (
            "033a8273eece6b0d82e95c3506617db5000e14ff0023325d0bb0274918bc6a6cdc",
            "a16568656c6c6f65776f726c64",
            "daf64db06dd42afbcefc20e5addbf2651212385ca58a7061d09ba973a29c5a82a9ecee154bd8224806a1f24e4851b5c85b4d12b8eae37c4a90f4712437d246cf",
            Err(VerifyError::HighS),
        ),
    ] {
        let public = p256::VerifyingKey::from_bytes(&bytes(public)).unwrap();
        let signature = p256::Signature::from_bytes(&hex(signature));
        let message = bytes(message);
        assert_eq!(public.verify(&message, &signature), expected);
        // A signature with a high `s` is good where either value may be.
        assert_eq!(public.verify_any_s(&message, &signature), Ok(()));
    }
    for (private, public) in KEYS_P256 {
        let key = p256::SigningKey::from_bytes(&hex(private)).unwrap();
        assert_eq!(key.verifying_key().to_bytes()[..], bytes(public)[..]);
    }
}

/// The signature fixtures and the `did:key` fixtures of the AT Protocol for secp256k1.
#[test]
fn the_fixtures_of_the_at_protocol_hold_for_secp256k1() {
    for (public, message, signature, expected) in [
        (
            "03a7d7fbf04846fa1fcff728ba594f3c5819345e88908e874b537ba5a65d1fc3bb",
            "a16568656c6c6f65776f726c64",
            "e56a5d22e11451f55461aa33b22f06d01ddc58ed3d72065b208c20d6dd9829d527fc51339ce9ddb33fea82261bf3dcf0c5809b07bd5fef240ae4bafb35ab1fa0",
            Ok(()),
        ),
        (
            "03a7d7fbf04846fa1fcff728ba594f3c5819345e88908e874b537ba5a65d1fc3bb",
            "a16568656c6c6f65776f726c64",
            "e56a5d22e11451f55461aa33b22f06d01ddc58ed3d72065b208c20d6dd9829d5d803aecc6316224cc0157dd9e40c230df52e41def1e8b117b4eda3919a8b21a1",
            Err(VerifyError::HighS),
        ),
    ] {
        let public = secp256k1::VerifyingKey::from_bytes(&bytes(public)).unwrap();
        let signature = secp256k1::Signature::from_bytes(&hex(signature));
        let message = bytes(message);
        assert_eq!(public.verify(&message, &signature), expected);
        // A signature with a high `s` is good where either value may be.
        assert_eq!(public.verify_any_s(&message, &signature), Ok(()));
    }
    for (private, public) in KEYS_SECP256K1 {
        let key = secp256k1::SigningKey::from_bytes(&hex(private)).unwrap();
        assert_eq!(key.verifying_key().to_bytes()[..], bytes(public)[..]);
    }
}

/// Private keys and their `did:key` public keys.
const KEYS_P256: [(&str, &str); 1] = [(
    "82ebbd63ebbd9ff60141a69bd4c9be282f2415e8eafa9d42c0ed396daccca979",
    "0230e4d86041888fcce87bc49a07f35e25612425a2545aafa08b649c981cfa8104",
)];
/// Private keys and their `did:key` public keys.
const KEYS_SECP256K1: [(&str, &str); 5] = [
    (
        "9085d2bef69286a6cbb51623c8fa258629945cd55ca705cc4e66700396894e0c",
        "03874c15c7fda20e539c6e5ba573c139884c351188799f5458b4b41f7924f235cd",
    ),
    (
        "f0f4df55a2b3ff13051ea814a8f24ad00f2e469af73c363ac7e9fb999a9072ed",
        "03d4b8cf1953bd38ea9f79a51c4fd4be325ff9c103b26db490d121a03201bd5343",
    ),
    (
        "6b0b91287ae3348f8c2f2552d766f30e3604867e34adc37ccbb74a8e6b893e02",
        "02b52d132694fdf9452926f8cc654c80d02d2823d97b556f1dd800e9b5844955d3",
    ),
    (
        "c0a6a7c560d37d7ba81ecee9543721ff48fea3e0fb827d42c1868226540fac15",
        "02c4561d755268fce5a438cdea327b7b97663ea98c576740a0c3f49925aca46cde",
    ),
    (
        "175a232d440be1e0788f25488a73d9416c04b6f924bea6354bf05dd2f1a75133",
        "039853d170080b6a03316f471c1fa1afd3257344e5a02e9c4cfdb2c4ab3f49cbc6",
    ),
];

const SIG_VER: [(&str, &str, &str, bool); 15] = [
    (
        "e4796db5f785f207aa30d311693b3702821dff1168fd2e04c0836825aefd850d9aa60326d88cde1a23c7745351392ca2288d632c264f197d05cd424a30336c19fd09bb229654f0222fcb881a4b35c290a093ac159ce13409111ff0358411133c24f5b8e2090d6db6558afc36f06ca1f6ef779785adba68db27a409859fc4c4a0",
        "0387f8f2b218f49845f6f10eec3877136269f5c1a54736dbdf69f89940cad41555",
        "d19ff48b324915576416097d2544f7cbdf8768b1454ad20e0baac50e211f23b0a3e81e59311cdfff2d4784949f7a2cb50ba6c3a91fa54710568e61aca3e847c6",
        false,
    ),
    (
        "069a6e6b93dfee6df6ef6997cd80dd2182c36653cef10c655d524585655462d683877f95ecc6d6c81623d8fac4e900ed0019964094e7de91f1481989ae1873004565789cbf5dc56c62aedc63f62f3b894c9c6f7788c8ecaadc9bd0e81ad91b2b3569ea12260e93924fdddd3972af5273198f5efda0746219475017557616170e",
        "035cf02a00d205bdfee2016f7421807fc38ae69e6b7ccd064ee689fc1a94a9f7d2",
        "dc23d130c6117fb5751201455e99f36f59aba1a6a21cf2d0e7481a97451d6693d6ce7708c18dbf35d4f8aa7240922dc6823f2e7058cbc1484fcad1599db5018c",
        false,
    ),
    (
        "df04a346cf4d0e331a6db78cca2d456d31b0a000aa51441defdb97bbeb20b94d8d746429a393ba88840d661615e07def615a342abedfa4ce912e562af714959896858af817317a840dcff85a057bb91a3c2bf90105500362754a6dd321cdd86128cfc5f04667b57aa78c112411e42da304f1012d48cd6a7052d7de44ebcc01de",
        "022ddfd145767883ffbb0ac003ab4a44346d08fa2570b3120dcce94562422244cb",
        "9913111cff6f20c5bf453a99cd2c2019a4e749a49724a08774d14e4c113edda89467cd4cd21ecb56b0cab0a9a453b43386845459127a952421f5c6382866c5cc",
        false,
    ),
    (
        "e1130af6a38ccb412a9c8d13e15dbfc9e69a16385af3c3f1e5da954fd5e7c45fd75e2b8c36699228e92840c0562fbf3772f07e17f1add56588dd45f7450e1217ad239922dd9c32695dc71ff2424ca0dec1321aa47064a044b7fe3c2b97d03ce470a592304c5ef21eed9f93da56bb232d1eeb0035f9bf0dfafdcc4606272b20a3",
        "03e424dc61d4bb3cb7ef4344a7f8957a0c5134e16f7a67c074f82e6e12f49abf3c",
        "bf96b99aa49c705c910be33142017c642ff540c76349b9dab72f981fd9347f4f17c55095819089c2e03b9cd415abdf12444e323075d98f31920b9e0f57ec871c",
        true,
    ),
    (
        "73c5f6a67456ae48209b5f85d1e7de7758bf235300c6ae2bdceb1dcb27a7730fb68c950b7fcada0ecc4661d3578230f225a875e69aaa17f1e71c6be5c831f22663bac63d0c7a9635edb0043ff8c6f26470f02a7bc56556f1437f06dfa27b487a6c4290d8bad38d4879b334e341ba092dde4e4ae694a9c09302e2dbf443581c08",
        "02e0fc6a6f50e1c57475673ee54e3a57f9a49f3328e743bf52f335e3eeaa3d2864",
        "1d75830cd36f4c9aa181b2c4221e87f176b7f05b7c87824e82e396c88315c407cb2acb01dac96efc53a32d4a0d85d0c2e48955214783ecf50a4f0414a319c05a",
        true,
    ),
    (
        "666036d9b4a2426ed6585a4e0fd931a8761451d29ab04bd7dc6d0c5b9e38e6c2b263ff6cb837bd04399de3d757c6c7005f6d7a987063cf6d7e8cb38a4bf0d74a282572bd01d0f41e3fd066e3021575f0fa04f27b700d5b7ddddf50965993c3f9c7118ed78888da7cb221849b3260592b8e632d7c51e935a0ceae15207bedd548",
        "03a849bef575cac3c6920fbce675c3b787136209f855de19ffe2e8d29b31a5ad86",
        "25acc3aa9d9e84c7abf08f73fa4195acc506491d6fc37cb9074528a7db87b9d69b21d5b5259ed3f2ef07dfec6cc90d3a37855d1ce122a85ba6a333f307d31537",
        false,
    ),
    (
        "7e80436bce57339ce8da1b5660149a20240b146d108deef3ec5da4ae256f8f894edcbbc57b34ce37089c0daa17f0c46cd82b5a1599314fd79d2fd2f446bd5a25b8e32fcf05b76d644573a6df4ad1dfea707b479d97237a346f1ec632ea5660efb57e8717a8628d7f82af50a4e84b11f21bdff6839196a880ae20b2a0918d58cd",
        "033dfb6f40f2471b29b77fdccba72d37c21bba019efa40c1c8f91ec405d7dcc5df",
        "548886278e5ec26bed811dbb72db1e154b6f17be70deb1b210107decb1ec2a5ae93bfebd2f14f3d827ca32b464be6e69187f5edbd52def4f96599c37d58eee75",
        false,
    ),
    (
        "1669bfb657fdc62c3ddd63269787fc1c969f1850fb04c933dda063ef74a56ce13e3a649700820f0061efabf849a85d474326c8a541d99830eea8131eaea584f22d88c353965dabcdc4bf6b55949fd529507dfb803ab6b480cd73ca0ba00ca19c438849e2cea262a1c57d8f81cd257fb58e19dec7904da97d8386e87b84948169",
        "0369b7667056e1e11d6caf6e45643f8b21e7a4bebda463c7fdbc13bc98efbd0214",
        "288f7a1cd391842cce21f00e6f15471c04dc182fe4b14d92dc18910879799790247b3c4e89a3bcadfea73c7bfd361def43715fa382b8c3edf4ae15d6e55e9979",
        false,
    ),
    (
        "3fe60dd9ad6caccf5a6f583b3ae65953563446c4510b70da115ffaa0ba04c076115c7043ab8733403cd69c7d14c212c655c07b43a7c71b9a4cffe22c2684788ec6870dc2013f269172c822256f9e7cc674791bf2d8486c0f5684283e1649576efc982ede17c7b74b214754d70402fb4bb45ad086cf2cf76b3d63f7fce39ac970",
        "03bf02cbcf6d8cc26e91766d8af0b164fc5968535e84c158eb3bc4e2d79c3cc682",
        "f5acb06c59c2b4927fb852faa07faf4b1852bbb5d06840935e849c4d293d1bad049dab79c89cc02f1484c437f523e080a75f134917fda752f2d5ca397addfe5d",
        false,
    ),
    (
        "983a71b9994d95e876d84d28946a041f8f0a3f544cfcc055496580f1dfd4e312a2ad418fe69dbc61db230cc0c0ed97e360abab7d6ff4b81ee970a7e97466acfd9644f828ffec538abc383d0e92326d1c88c55e1f46a668a039beaa1be631a89129938c00a81a3ae46d4aecbf9707f764dbaccea3ef7665e4c4307fa0b0a3075c",
        "03224a4d65b958f6d6afb2904863efd2a734b31798884801fcab5a590f4d6da9de",
        "87b93ee2fecfda54deb8dff8e426f3c72c8864991f8ec2b3205bb3b416de93d24044a24df85be0cc76f21a4430b75b8e77b932a87f51e4eccbc45c263ebf8f66",
        false,
    ),
    (
        "4a8c071ac4fd0d52faa407b0fe5dab759f7394a5832127f2a3498f34aac287339e043b4ffa79528faf199dc917f7b066ad65505dab0e11e6948515052ce20cfdb892ffb8aa9bf3f1aa5be30a5bbe85823bddf70b39fd7ebd4a93a2f75472c1d4f606247a9821f1a8c45a6cb80545de2e0c6c0174e2392088c754e9c8443eb5af",
        "0243691c7795a57ead8c5c68536fe934538d46f12889680a9cb6d055a066228369",
        "8acd62e8c262fa50dd9840480969f4ef70f218ebf8ef9584f199031132c6b1cecfca7ed3d4347fb2a29e526b43c348ae1ce6c60d44f3191b6d8ea3a2d9c92154",
        false,
    ),
    (
        "0a3a12c3084c865daf1d302c78215d39bfe0b8bf28272b3c0b74beb4b7409db0718239de700785581514321c6440a4bbaea4c76fa47401e151e68cb6c29017f0bce4631290af5ea5e2bf3ed742ae110b04ade83a5dbd7358f29a85938e23d87ac8233072b79c94670ff0959f9c7f4517862ff829452096c78f5f2e9a7e4e9216",
        "039157dbfcf8cf385f5bb1568ad5c6e2a8652ba6dfc63bc1753edf5268cb7eb596",
        "dfaea6f297fa320b707866125c2a7d5d515b51a503bee817de9faa343cc48eeb8f780ad713f9c3e5a4f7fa4c519833dfefc6a7432389b1e4af463961f09764f2",
        false,
    ),
    (
        "785d07a3c54f63dca11f5d1a5f496ee2c2f9288e55007e666c78b007d95cc28581dce51f490b30fa73dc9e2d45d075d7e3a95fb8a9e1465ad191904124160b7c60fa720ef4ef1c5d2998f40570ae2a870ef3e894c2bc617d8a1dc85c3c55774928c38789b4e661349d3f84d2441a3b856a76949b9f1f80bc161648a1cad5588e",
        "03072b10c081a4c1713a294f248aef850e297991aca47fa96a7470abe3b8acfdda",
        "09f5483eccec80f9d104815a1be9cc1a8e5b12b6eb482a65c6907b7480cf4f19a4f90e560c5e4eb8696cb276e5165b6a9d486345dedfb094a76e8442d026378d",
        false,
    ),
    (
        "76f987ec5448dd72219bd30bf6b66b0775c80b394851a43ff1f537f140a6e7229ef8cd72ad58b1d2d20298539d6347dd5598812bc65323aceaf05228f738b5ad3e8d9fe4100fd767c2f098c77cb99c2992843ba3eed91d32444f3b6db6cd212dd4e5609548f4bb62812a920f6e2bf1581be1ebeebdd06ec4e971862cc42055ca",
        "0309308ea5bfad6e5adf408634b3d5ce9240d35442f7fe116452aaec0d25be8c24",
        "5cc8aa7c35743ec0c23dde88dabd5e4fcd0192d2116f6926fef788cddb754e739c9c045ebaa1b828c32f82ace0d18daebf5e156eb7cbfdc1eff4399a8a900ae7",
        false,
    ),
    (
        "60cd64b2cd2be6c33859b94875120361a24085f3765cb8b2bf11e026fa9d8855dbe435acf7882e84f3c7857f96e2baab4d9afe4588e4a82e17a78827bfdb5ddbd1c211fbc2e6d884cddd7cb9d90d5bf4a7311b83f352508033812c776a0e00c003c7e0d628e50736c7512df0acfa9f2320bd102229f46495ae6d0857cc452a84",
        "022d98ea01f754d34bbc3003df5050200abf445ec728556d7ed7d5c54c55552b6d",
        "06108e525f845d0155bf60193222b3219c98e3d49424c2fb2a0987f825c1795962b5cdd591e5b507e560167ba8f6f7cda74673eb315680cb89ccbc4eec477dce",
        true,
    ),
];

const SIG_GEN: [(&str, &str, &str, &str); 15] = [
    (
        "519b423d715f8b581f4fa8ee59f4771a5b44c8130b4e3eacca54a56dda72b464",
        "031ccbe91c075fc7f4f033bfa248db8fccd3565de94bbfb12f3c59ff46c271bf83",
        "5905238877c77421f73e43ee3da6f2d9e2ccad5fc942dcec0cbd25482935faaf416983fe165b1a045ee2bcd2e6dca3bdf46c4310a7461f9a37960ca672d3feb5473e253605fb1ddfd28065b53cb5858a8ad28175bf9bd386a5e471ea7a65c17cc934a9d791e91491eb3754d03799790fe2d308d16146d5c9b0d0debd97d79ce8",
        "f3ac8061b514795b8843e3d6629527ed2afd6b1f6a555a7acabb5e6f79c8c2ac8bf77819ca05a6b2786c76262bf7371cef97b218e96f175a3ccdda2acc058903",
    ),
    (
        "0f56db78ca460b055c500064824bed999a25aaf48ebb519ac201537b85479813",
        "03e266ddfdc12668db30d4ca3e8f7749432c416044f2d2b8c10bf3d4012aeffa8a",
        "c35e2f092553c55772926bdbe87c9796827d17024dbb9233a545366e2e5987dd344deb72df987144b8c6c43bc41b654b94cc856e16b96d7a821c8ec039b503e3d86728c494a967d83011a0e090b5d54cd47f4e366c0912bc808fbb2ea96efac88fb3ebec9342738e225f7c7c2b011ce375b56621a20642b4d36e060db4524af1",
        "976d3a4e9d23326dc0baa9fa560b7c4e53f42864f508483a6473b6a11079b2db1b766e9ceb71ba6c01dcd46e0af462cd4cfa652ae5017d4555b8eeefe36e1932",
    ),
    (
        "e283871239837e13b95f789e6e1af63bf61c918c992e62bca040d64cad1fc2ef",
        "0274ccd8a62fba0e667c50929a53f78c21b8ff0c3c737b0b40b1750b2302b0bde8",
        "3c054e333a94259c36af09ab5b4ff9beb3492f8d5b4282d16801daccb29f70fe61a0b37ffef5c04cd1b70e85b1f549a1c4dc672985e50f43ea037efa9964f096b5f62f7ffdf8d6bfb2cc859558f5a393cb949dbd48f269343b5263dcdb9c556eca074f2e98e6d94c2c29a677afaf806edf79b15a3fcd46e7067b7669f83188ee",
        "35fb60f5ca0f3ca08542fb3cc641c8263a2cab7a90ee6a5e1583fac2bb6f6bd1ee59d81bc9db1055cc0ed97b159d8784af04e98511d0a9a407b99bb292572e96",
    ),
    (
        "a3d2d3b7596f6592ce98b4bfe10d41837f10027a90d7bb75349490018cf72d07",
        "03322f80371bf6e044bc49391d97c1714ab87f990b949bc178cb7c43b7c22d89e1",
        "0989122410d522af64ceb07da2c865219046b4c3d9d99b01278c07ff63eaf1039cb787ae9e2dd46436cc0415f280c562bebb83a23e639e476a02ec8cff7ea06cd12c86dcc3adefbf1a9e9a9b6646c7599ec631b0da9a60debeb9b3e19324977f3b4f36892c8a38671c8e1cc8e50fcd50f9e51deaf98272f9266fc702e4e57c30",
        "d7c562370af617b581c84a2468cc8bd50bb1cbf322de41b7887ce07c0e5884cab46d9f2d8c4bf83546ff178f1d78937c008d64e8ecc5cbb825cb21d94d670d89",
    ),
    (
        "53a0e8a8fe93db01e7ae94e1a9882a102ebd079b3a535827d583626c272d280d",
        "031bcec4570e1ec2436596b8ded58f60c3b1ebc6a403bc5543040ba82963057244",
        "dc66e39f9bbfd9865318531ffe9207f934fa615a5b285708a5e9c46b7775150e818d7f24d2a123df3672fff2094e3fd3df6fbe259e3989dd5edfcccbe7d45e26a775a5c4329a084f057c42c13f3248e3fd6f0c76678f890f513c32292dd306eaa84a59abe34b16cb5e38d0e885525d10336ca443e1682aa04a7af832b0eee4e7",
        "18caaf7b663507a8bcd992b836dec9dc5703c080af5e51dfa3a9a7c38718260477c68928ac3b88d985fb43fb615fb7ff45c18ba5c81af796c613dfa98352d29c",
    ),
    (
        "4af107e8e2194c830ffb712a65511bc9186a133007855b49ab4b3833aefc4a1d",
        "03a32e50be3dae2c8ba3f5e4bdae14cf7645420d425ead94036c22dd6c4fc59e00",
        "600974e7d8c5508e2c1aab0783ad0d7c4494ab2b4da265c2fe496421c4df238b0be25f25659157c8a225fb03953607f7df996acfd402f147e37aee2f1693e3bf1c35eab3ae360a2bd91d04622ea47f83d863d2dfecb618e8b8bdc39e17d15d672eee03bb4ce2cc5cf6b217e5faf3f336fdd87d972d3a8b8a593ba85955cc9d71",
        "8524c5024e2d9a73bde8c72d9129f57873bbad0ed05215a372a84fdbc78f2e68d18c2caf3b1072f87064ec5e8953f51301cada03469c640244760328eb5a05cb",
    ),
    (
        "78dfaa09f1076850b3e206e477494cddcfb822aaa0128475053592c48ebaf4ab",
        "028bcfe2a721ca6d753968f564ec4315be4857e28bef1908f61a366b1f03c97479",
        "dfa6cb9b39adda6c74cc8b2a8b53a12c499ab9dee01b4123642b4f11af336a91a5c9ce0520eb2395a6190ecbf6169c4cba81941de8e76c9c908eb843b98ce95e0da29c5d4388040264e05e07030a577cc5d176387154eabae2af52a83e85c61c7c61da930c9b19e45d7e34c8516dc3c238fddd6e450a77455d534c48a152010b",
        "c5a186d72df452015480f7f338970bfe825087f05c0088d95305f87aacc9b25484a58f9e9d9e735344b316b1aa1ab5185665b85147dc82d92e969d7bee31ca30",
    ),
    (
        "80e692e3eb9fcd8c7d44e7de9f7a5952686407f90025a1d87e52c7096a62618a",
        "03a88bc8430279c8c0400a77d751f26c0abc93e5de4ad9a4166357952fe041e767",
        "51d2547cbff92431174aa7fc7302139519d98071c755ff1c92e4694b58587ea560f72f32fc6dd4dee7d22bb7387381d0256e2862d0644cdf2c277c5d740fa089830eb52bf79d1e75b8596ecf0ea58a0b9df61e0c9754bfcd62efab6ea1bd216bf181c5593da79f10135a9bc6e164f1854bc8859734341aad237ba29a81a3fc8b",
        "9d0c6afb6df3bced455b459cc21387e14929392664bb8741a3693a1795ca6902d7f9ddd191f1f412869429209ee3814c75c72fa46a9cccf804a2f5cc0b7e739f",
    ),
    (
        "5e666c0db0214c3b627a8e48541cc84a8b6fd15f300da4dff5d18aec6c55b881",
        "031bc487570f040dc94196c9befe8ab2b6de77208b1f38bdaae28f9645c4d2bc3a",
        "558c2ac13026402bad4a0a83ebc9468e50f7ffab06d6f981e5db1d082098065bcff6f21a7a74558b1e8612914b8b5a0aa28ed5b574c36ac4ea5868432a62bb8ef0695d27c1e3ceaf75c7b251c65ddb268696f07c16d2767973d85beb443f211e6445e7fe5d46f0dce70d58a4cd9fe70688c035688ea8c6baec65a5fc7e2c93e8",
        "2f9e2b4e9f747c657f705bffd124ee178bbc5391c86d056717b140c153570fd9f5413bfd85949da8d83de83ab0d19b2986613e224d1901d76919de23ccd03199",
    ),
    (
        "f73f455271c877c4d5334627e37c278f68d143014b0a05aa62f308b2101c5308",
        "02b8188bd68701fc396dab53125d4d28ea33a91daf6d21485f4770f6ea8c565dde",
        "4d55c99ef6bd54621662c3d110c3cb627c03d6311393b264ab97b90a4b15214a5593ba2510a53d63fb34be251facb697c973e11b665cb7920f1684b0031b4dd370cb927ca7168b0bf8ad285e05e9e31e34bc24024739fdc10b78586f29eff94412034e3b606ed850ec2c1900e8e68151fc4aee5adebb066eb6da4eaa5681378e",
        "1cc628533d0004b2b20e7f4baad0b8bb5e0673db159bbccf92491aef61fc9620880e0bbf82a8cf818ed46ba03cf0fc6c898e36fca36cc7fdb1d2db7503634430",
    ),
    (
        "b20d705d9bd7c2b8dc60393a5357f632990e599a0975573ac67fd89b49187906",
        "0351f99d2d52d4a6e734484a018b7ca2f895c2929b6754a3a03224d07ae61166ce",
        "f8248ad47d97c18c984f1f5c10950dc1404713c56b6ea397e01e6dd925e903b4fadfe2c9e877169e71ce3c7fe5ce70ee4255d9cdc26f6943bf48687874de64f6cf30a012512e787b88059bbf561162bdcc23a3742c835ac144cc14167b1bd6727e940540a9c99f3cbb41fb1dcb00d76dda04995847c657f4c19d303eb09eb48a",
        "9886ae46c1415c3bc959e82b760ad760aab66885a84e620aa339fdf102465c422bf3a80bc04faa35ebecc0f4864ac02d349f6f126e0f988501b8d3075409a26c",
    ),
    (
        "d4234bebfbc821050341a37e1240efe5e33763cbbb2ef76a1c79e24724e5a5e7",
        "038fb287f0202ad57ae841aea35f29b2e1d53e196d0ddd9aec24813d64c0922fb7",
        "3b6ee2425940b3d240d35b97b6dcd61ed3423d8e71a0ada35d47b322d17b35ea0472f35edd1d252f87b8b65ef4b716669fc9ac28b00d34a9d66ad118c9d94e7f46d0b4f6c2b2d339fd6bcd351241a387cc82609057048c12c4ec3d85c661975c45b300cb96930d89370a327c98b67defaa89497aa8ef994c77f1130f752f94a4",
        "490efd106be11fc365c7467eb89b8d39e15d65175356775deab211163c2504cb644300fc0da4d40fb8c6ead510d14f0bd4e1321a469e9c0a581464c7186b7aa7",
    ),
    (
        "b58f5211dff440626bb56d0ad483193d606cf21f36d9830543327292f4d25d8c",
        "0268229b48c2fe19d3db034e4c15077eb7471a66031f28a980821873915298ba76",
        "c5204b81ec0a4df5b7e9fda3dc245f98082ae7f4efe81998dcaa286bd4507ca840a53d21b01e904f55e38f78c3757d5a5a4a44b1d5d4e480be3afb5b394a5d2840af42b1b4083d40afbfe22d702f370d32dbfd392e128ea4724d66a3701da41ae2f03bb4d91bb946c7969404cb544f71eb7a49eb4c4ec55799bda1eb545143a7",
        "e67a9717ccf96841489d6541f4f6adb12d17b59a6bef847b6183b8fcf16a32eb9ae6ba6d637706849a6a9fc388cf0232d85c26ea0d1fe7437adb48de58364333",
    ),
    (
        "54c066711cdb061eda07e5275f7e95a9962c6764b84f6f1f3ab5a588e0a2afb1",
        "020a7dbb8bf50cb605eb2268b081f26d6b08e012f952c4b70a5a1e6e7d46af98bb",
        "72e81fe221fb402148d8b7ab03549f1180bcc03d41ca59d7653801f0ba853add1f6d29edd7f9abc621b2d548f8dbf8979bd16608d2d8fc3260b4ebc0dd42482481d548c7075711b5759649c41f439fad69954956c9326841ea6492956829f9e0dc789f73633b40f6ac77bcae6dfc7930cfe89e526d1684365c5b0be2437fdb01",
        "b53ce4da1aa7c0dc77a1896ab716b921499aed78df725b1504aba1597ba0c64bd7c246dc7ad0e67700c373edcfdd1c0a0495fc954549ad579df6ed1438840851",
    ),
    (
        "34fa4682bf6cb5b16783adcd18f0e6879b92185f76d7c920409f904f522db4b1",
        "02105d22d9c626520faca13e7ced382dcbe93498315f00cc0ac39c4821d0d73737",
        "21188c3edd5de088dacc1076b9e1bcecd79de1003c2414c3866173054dc82dde85169baa77993adb20c269f60a5226111828578bcc7c29e6e8d2dae81806152c8ba0c6ada1986a1983ebeec1473a73a04795b6319d48662d40881c1723a706f516fe75300f92408aa1dc6ae4288d2046f23c1aa2e54b7fb6448a0da922bd7f34",
        "542c40a18140a6266d6f0286e24e9a7bad7650e72ef0e2131e629c076d9626634f7f65305e24a6bbb5cff714ba8f5a2cee5bdc89ba8d75dcbf21966ce38eb66f",
    ),
];
