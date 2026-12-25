// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Published answers, on every path this host runs, one-shot and streaming.
//!
//! Every expected value is copied from a publication of NIST:
//!
//! * `EXAMPLES_*`: the messages "abc" and the one with two blocks from the
//!   example values for each algorithm (Cryptographic Standards and
//!   Guidelines, `SHA224.pdf`, `SHA256.pdf`, `SHA384.pdf` and `SHA512.pdf`),
//!   and one million "a" from FIPS 180-2 with its change notice 1, appendices
//!   B.3, C.3 and D.3 and section 3 of the notice's SHA-224 examples.
//! * `CAVP_*` and `MONTE_*`: the byte-oriented test vectors of the
//!   Cryptographic Algorithm Validation Program, `shabytetestvectors.zip` with
//!   the SHA-256
//!   `929ef80b7b3418aca026643f6f248815913b60e01741a44bba9e118067f4c9b8`.
//!
//! The CAVP lengths are those around the end of a block: the padding fits
//! behind 55 bytes and not behind 56 with blocks of 64 bytes, and behind 111
//! and not 112 with blocks of 128 bytes.

#![forbid(unsafe_code)]

mod support;

use support::{WIDTHS, Width, finish};
use thin_rust_sha2::{Sha256Batch, Sha256BatchBackend};

const TWO_BLOCKS_OF_64: &str = "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
const TWO_BLOCKS_OF_128: &str = "abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmn\
                                 hijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu";

/// SHA-224 of "abc", of the example with two blocks and of one million "a".
const EXAMPLES_224: [&str; 3] = [
    "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7",
    "75388b16512776cc5dba5da1fd890150b0c6455cb4f58b1952522525",
    "20794655980c91d8bbb4c1ea97618a4bf03f42581948b2ee4ee7ad67",
];

/// SHA-256 of "abc", of the example with two blocks and of one million "a".
const EXAMPLES_256: [&str; 3] = [
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
    "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
];

/// SHA-384 of "abc", of the example with two blocks and of one million "a".
const EXAMPLES_384: [&str; 3] = [
    "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc23\
     58baeca134c825a7",
    "09330c33f71147e83d192fc782cd1b4753111b173b3b05d22fa08086e3b0f712fcc7c71a557e2db9\
     66c3e9fa91746039",
    "9d0e1809716474cb086e834e310a4a1ced149e9c00f248527972cec5704c2a5b07b8b3dc38ecc4eb\
     ae97ddd87f3d8985",
];

/// SHA-512 of "abc", of the example with two blocks and of one million "a".
const EXAMPLES_512: [&str; 3] = [
    "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a8\
     36ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
    "8e959b75dae313da8cf4f72814fc143f8f7779c6eb9f7fa17299aeadb6889018501d289e4900f7e4\
     331b99dec4b5433ac7d329eeb6dd26545e96e55b874be909",
    "e718483d0ce769644e2e42c7bc15b4638e1f98b13b2044285632a803afa973ebde0ff244877ea60a\
     4cb0432ce577c31beb009c5c2c49aa2e4eadb217ad8cc09b",
];

/// SHA-224: `SHA224ShortMsg.rsp`, then the first case of `SHA224LongMsg.rsp`.
const CAVP_224: [(&str, &str); 7] = [
    (
        "",
        "d14a028c2a3a2bc9476102bb288234c415a2b01f828ea62ac5b3e42f",
    ),
    (
        "84",
        "3cd36921df5d6963e73739cf4d20211e2d8877c19cff087ade9d0e3a",
    ),
    (
        "445e8698eeb8accbaac4ffa7d934fffd16014a430ef70f3a9174c6cfe96d1e3f6ab1377f4a7212db\
         b30146dd17d9f470c4dffc45b8e871",
        "4c7ae028c0fe61f2a9cada61fae30685b77f04c6442576e912af9fa6",
    ),
    (
        "52839f2f0853a30df14ec897a1914c685c1ac21470d00654c8c37663bfb65fa732dbb694d9dd09ce\
         d723b48d8f545846ba168988b61cc724",
        "2f755a57674b49d5c25cb37348f35b6fd2de2552c749f2645ba63d20",
    ),
    (
        "716944de41710c29b659be10480bb25a351a39e577ee30e8f422d57cf62ad95bda39b6e70c61426e\
         33fd84aca84cc7912d5eee45dc34076a5d2323a15c7964",
        "61645ac748db567ac862796b8d06a47afebfa2e1783d5c5f3bcd81e2",
    ),
    (
        "a3310ba064be2e14ad32276e18cd0310c933a6e650c3c754d0243c6c61207865b4b65248f66a08ed\
         f6e0832689a9dc3a2e5d2095eeea50bd862bac88c8bd318d",
        "b2a5586d9cbf0baa999157b4af06d88ae08d7c9faab4bc1a96829d65",
    ),
    (
        "f149e41d848f59276cfddd743bafa9a90e1ee4a263a118142b33e3702176ef0a59f8237a1cb51b42\
         f3ded6b202d9af0997898fdd03cf60bda951c514547a0850cec25444ae2f24cb711bfbafcc3956c9\
         41d3de69f155e3f8b10f06db5f37359b772ddd43e1035a0a0d3db33242d5843033833b0dd43b870c\
         6bf60e8deab55f317cc3273f5e3ba747f0cb65050cb7228796210d9254873643008d45f29cfd6c5b\
         060c9a",
        "9db6dc3a23abd7b6c3d72c38f4843c7de48a71d0ba91a86b18393e5f",
    ),
];

/// The seed and the last checkpoint of `SHA224Monte.rsp`.
const MONTE_224: (&str, &str) = (
    "ed2b70d575d9d0b4196ae84a03eed940057ea89cdd729b95b7d4e6a5",
    "27033d2d89329ba9d2a39c0292552a5f1f945c115d5abf2064e93754",
);

/// SHA-256: `SHA256ShortMsg.rsp`, then the first case of `SHA256LongMsg.rsp`.
const CAVP_256: [(&str, &str); 7] = [
    (
        "",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    ),
    (
        "d3",
        "28969cdfa74a12c82f3bad960b0b000aca2ac329deea5c2328ebc6f2ba9802c1",
    ),
    (
        "3ebfb06db8c38d5ba037f1363e118550aad94606e26835a01af05078533cc25f2f39573c04b632f6\
         2f68c294ab31f2a3e2a1a0d8c2be51",
        "6595a2ef537a69ba8583dfbf7f5bec0ab1f93ce4c8ee1916eff44a93af5749c4",
    ),
    (
        "2d52447d1244d2ebc28650e7b05654bad35b3a68eedc7f8515306b496d75f3e73385dd1b00262502\
         4b81a02f2fd6dffb6e6d561cb7d0bd7a",
        "cfb88d6faf2de3a69d36195acec2e255e2af2b7d933997f348e09f6ce5758360",
    ),
    (
        "e2f76e97606a872e317439f1a03fcd92e632e5bd4e7cbc4e97f1afc19a16fde92d77cbe546416b51\
         640cddb92af996534dfd81edb17c4424cf1ac4d75aceeb",
        "18041bd4665083001fba8c5411d2d748e8abbfdcdfd9218cb02b68a78e7d4c23",
    ),
    (
        "5a86b737eaea8ee976a0a24da63e7ed7eefad18a101c1211e2b3650c5187c2a8a650547208251f6d\
         4237e661c7bf4c77f335390394c37fa1a9f9be836ac28509",
        "42e61e174fbb3897d6dd6cef3dd2802fe67b331953b06114a65c772859dfc1aa",
    ),
    (
        "451101250ec6f26652249d59dc974b7361d571a8101cdfd36aba3b5854d3ae086b5fdd4597721b66\
         e3c0dc5d8c606d9657d0e323283a5217d1f53f2f284f57b85c8a61ac8924711f895c5ed90ef17745\
         ed2d728abd22a5f7a13479a462d71b56c19a74a40b655c58edfe0a188ad2cf46cbf30524f65d423c\
         837dd1ff2bf462ac4198007345bb44dbb7b1c861298cdf61982a833afc728fae1eda2f87aa2c9480\
         858bec",
        "3c593aa539fdcdae516cdf2f15000f6634185c88f505b39775fb9ab137a10aa2",
    ),
];

/// The seed and the last checkpoint of `SHA256Monte.rsp`.
const MONTE_256: (&str, &str) = (
    "6d1e72ad03ddeb5de891e572e2396f8da015d899ef0e79503152d6010a3fe691",
    "6a912ba4188391a78e6f13d88ed2d14e13afce9db6f7dcbf4a48c24f3db02778",
);

/// SHA-384: `SHA384ShortMsg.rsp`, then the first case of `SHA384LongMsg.rsp`.
const CAVP_384: [(&str, &str); 7] = [
    (
        "",
        "38b060a751ac96384cd9327eb1b1e36a21fdb71114be07434c0cc7bf63f6e1da274edebfe76f65fb\
         d51ad2f14898b95b",
    ),
    (
        "c5",
        "b52b72da75d0666379e20f9b4a79c33a329a01f06a2fb7865c9062a28c1de860ba432edfd86b4cb1\
         cb8a75b46076e3b1",
    ),
    (
        "a04f390a9cc2effad05db80d9076a8d4b6cc8bba97b27b423670b290b8e69c2b187230011c1481ac\
         88d090f39154659494db5e410851c6e8b2b8a93717cae76037e0881978124fe7e1a0929d8891491f\
         4e99646cc94062dc82411fa66130eda46560e75b98048236439465125e737b",
        "e7089d72945cef851e689b4409cfb63d135f0b5cdfb0dac6c3a292dd70371ab4b79da1997d799290\
         6ac7213502662920",
    ),
    (
        "f419494c3c6d0727b3395a483a2167182a7252f4fd099c2d4b71b053f94bb8b3adf3b51e8460cfec\
         084ce9415c95798fbae4975c208c544645b54c44d2b97f2ecfce5c805be61f5ba1d35dcc07afdd51\
         a87baa990506668cf710e18be9b0ebf943f366fa29c69f7a6616de72a3353b66",
        "aead8688c58c6ba4e9cadb4756b465dce0fb06f1cfaa478197f2ea89414e47e9572034adfed16070\
         3c79b82b3fd7ab78",
    ),
    (
        "dbed7612448d46cbe0a384d1c93233f02ffd1c984ba765299518656d3723b766c1658d4b1e7047cd\
         c729459e366ef9349efc40cbd990f2a9a24db7a5045e1dea12dce8f9d9f2aaed933f93031e7b8959\
         ac5e7bf6bbbdf30b48f7eb783f8fe292371a2f245c5c94b4acae160767a20ce7c0ea7723d97691d8\
         eedda9efd1fe2d",
        "fb531a1ed181c732311e56f4b56ed91dcacc0dd6bf1eb4a44be6f87dd7cb1ef9dfb0310f4a79eaaa\
         3f32bf3914d8624e",
    ),
    (
        "3bf52cc5ee86b9a0190f390a5c0366a560b557000dbe5115fd9ee11630a62769011575f15881198f\
         227876e8fe685a6939bc8b89fd48a34ec5e71e131462b2886794dffa68ccc6d564733e67ffef25e6\
         27c6f4b5460796e3bce67bf58ca6e8e555bc916a8531697ac948b90dc8616f25101db90b50c3d3db\
         c9e21e42ff387187",
        "12b6cb35eda92ee37356ddee77781a17b3d90e563824a984faffc6fdd1693bd7626039635563cfc3\
         b9a2b00f9c65eefd",
    ),
    (
        "62c6a169b9be02b3d7b471a964fc0bcc72b480d26aecb2ed460b7f50016ddaf04c51218783f3aadf\
         dff5a04ded030d7b3fb7376b61ba30b90e2da921a4470740d63fb99fa16cc8ed81abaf8ce4016e50\
         df81da832070372c24a80890aa3a26fa675710b8fb718266249d496f313c55d0bada101f8f56eecc\
         ee4345a8f98f60a36662cfda794900d12f9414fcbdfdeb85388a814996b47e24d5c8086e7a8edcc5\
         3d299d0d033e6bb60c58b83d6e8b57f6c258d6081dd10eb942fdf8ec157ec3e75371235a8196eb9d\
         22b1de3a2d30c2abbe0db7650cf6c7159bacbe29b3a93c92100508",
        "0730e184e7795575569f87030260bb8e54498e0e5d096b18285e988d245b6f3486d1f2447d5f85bc\
         be59d5689fc49425",
    ),
];

/// The seed and the last checkpoint of `SHA384Monte.rsp`.
const MONTE_384: (&str, &str) = (
    "edff07255c71b54a9beae52cdfa083569a08be89949cbba73ddc8acf429359ca5e5be7a673633ca0\
     d9709848f522a9df",
    "ccde4359f23e64579c5c0380df837ee950928aa82937a2d2ed33d216e707c46d847efa5ca52dcbda\
     551145e164fbd594",
);

/// SHA-512: `SHA512ShortMsg.rsp`, then the first case of `SHA512LongMsg.rsp`.
const CAVP_512: [(&str, &str); 7] = [
    (
        "",
        "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0\
         ff8318d2877eec2f63b931bd47417a81a538327af927da3e",
    ),
    (
        "21",
        "3831a6a6155e509dee59a7f451eb35324d8f8f2df6e3708894740f98fdee23889f4de5adb0c5010d\
         fb555cda77c8ab5dc902094c52de3278f35a75ebc25f093a",
    ),
    (
        "324533e685f1852e358eea8ea8b81c288b3f3beb1f2bc2b8d3fdbac318382e3d7120de30c9c237aa\
         0a34831deb1e5e060a7969cd3a9742ec1e64b354f7eb290cba1c681c66cc7ea994fdf5614f604d1a\
         2718aab581c1c94931b1387e4b7dc73635bf3a7301174075fa70a9227d85d3",
        "3b26c5170729d0814153becb95f1b65cd42f9a6d0649d914e4f69d938b5e9dc041cd0f5c8da0b484\
         d7c7bc7b1bdefb08fe8b1bfedc81109345bc9e9a399feedf",
    ),
    (
        "518985977ee21d2bf622a20567124fcbf11c72df805365835ab3c041f4a9cd8a0ad63c9dee1018aa\
         21a9fa3720f47dc48006f1aa3dba544950f87e627f369bc2793ede21223274492cceb77be7eea50e\
         5a509059929a16d33a9f54796cde5770c74bd3ecc25318503f1a41976407aff2",
        "c00926a374cde55b8fbd77f50da1363da19744d3f464e07ce31794c5a61b6f9c85689fa1cfe13655\
         3527fd876be91673c2cac2dd157b2defea360851b6d92cf4",
    ),
    (
        "c13e6ca3abb893aa5f82c4a8ef754460628af6b75af02168f45b72f8f09e45ed127c203bc7bb80ff\
         0c7bd96f8cc6d8110868eb2cfc01037d8058992a6cf2effcbfe498c842e53a2e68a793867968ba18\
         efc4a78b21cdf6a11e5de821dcabab14921ddb33625d48a13baffad6fe8272dbdf4433bd0f7b813c\
         981269c388f001",
        "6e56f77f6883d0bd4face8b8d557f144661989f66d51b1fe4b8fc7124d66d9d20218616fea1bcf86\
         c08d63bf8f2f21845a3e519083b937e70aa7c358310b5a7c",
    ),
    (
        "fd2203e467574e834ab07c9097ae164532f24be1eb5d88f1af7748ceff0d2c67a21f4e4097f9d3bb\
         4e9fbf97186e0db6db0100230a52b453d421f8ab9c9a6043aa3295ea20d2f06a2f37470d8a99075f\
         1b8a8336f6228cf08b5942fc1fb4299c7d2480e8e82bce175540bdfad7752bc95b577f229515394f\
         3ae5cec870a4b2f8",
        "a21b1077d52b27ac545af63b32746c6e3c51cb0cb9f281eb9f3580a6d4996d5c9917d2a6e484627a\
         9d5a06fa1b25327a9d710e027387fc3e07d7c4d14c6086cc",
    ),
    (
        "4f05600950664d5190a2ebc29c9edb89c20079a4d3e6bc3b27d75e34e2fa3d02768502bd69790078\
         598d5fcf3d6779bfed1284bbe5ad72fb456015181d9587d6e864c940564eaafb4f2fead4346ea09b\
         6877d9340f6b82eb1515880872213da3ad88feba9f4f13817a71d6f90a1a17c43a15c038d988b5b2\
         9edffe2d6a062813cedbe852cde302b3e33b696846d2a8e36bd680efcc6cd3f9e9a4c1ae8cac10cc\
         5244d131677140399176ed46700019a004a163806f7fa467fc4e17b4617bbd7641aaff7ff56396ba\
         8c08a8be100b33a20b5daf134a2aefa5e1c3496770dcf6baa4f7bb",
        "a9db490c708cc72548d78635aa7da79bb253f945d710e5cb677a474efc7c65a2aab45bc7ca1113c8\
         ce0f3c32e1399de9c459535e8816521ab714b2a6cd200525",
    ),
];

/// The seed and the last checkpoint of `SHA512Monte.rsp`.
const MONTE_512: (&str, &str) = (
    "5c337de5caf35d18ed90b5cddfce001ca1b8ee8602f367e7c24ccca6f893802fb1aca7a3dae32dcd\
     60800a59959bc540d63237876b799229ae71a2526fbc52cd",
    "4aa7dad74eb51d09a6ae7735c4b795b078f51c314f14f42a0d63071e13bdc5fd9f51612e77b36d44\
     567502a3b5eb66c609ec017e51d8df93e58d1a44f3c1e375",
);
const EXAMPLES: [[&str; 3]; 4] = [EXAMPLES_224, EXAMPLES_256, EXAMPLES_384, EXAMPLES_512];
const CAVP: [[(&str, &str); 7]; 4] = [CAVP_224, CAVP_256, CAVP_384, CAVP_512];
const MONTE: [(&str, &str); 4] = [MONTE_224, MONTE_256, MONTE_384, MONTE_512];

fn unhex(digits: &str) -> Vec<u8> {
    let (pairs, _) = digits.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .map(|pair| {
            let digits = core::str::from_utf8(pair).unwrap_or_default();
            u8::from_str_radix(digits, 16).unwrap_or_else(|_| unreachable!("two digits"))
        })
        .collect()
}

/// `message` on every path: in one call, and in streaming pieces of `piece`
/// bytes.
fn check(width: &Width, message: &[u8], piece: usize, expected: &str) {
    let expected = unhex(expected);
    let label = format!("{} of {} bytes", width.name, message.len());
    assert_eq!((width.digest)(message), expected, "{label}");
    for (path, found) in (width.paths)(message) {
        assert_eq!(found, expected, "{label} on {path}");
    }
    for (path, mut hasher) in (width.hashers)() {
        for part in message.chunks(piece) {
            hasher.update(part);
        }
        assert_eq!(finish(&mut *hasher), expected, "{label} streamed on {path}");
    }
}

#[test]
fn nist_example_values() {
    let million = vec![b'a'; 1_000_000];
    for (width, answers) in WIDTHS.iter().zip(EXAMPLES) {
        let long = if width.block_len == 64 {
            TWO_BLOCKS_OF_64
        } else {
            TWO_BLOCKS_OF_128
        };
        for (message, expected) in [b"abc", long.as_bytes(), &million].into_iter().zip(answers) {
            check(width, message, 1009, expected);
        }
    }
}

/// Byte by byte, and in one call.
#[test]
fn cavp_messages_around_the_padding_boundaries() {
    for (width, cases) in WIDTHS.iter().zip(CAVP) {
        for (message, expected) in cases {
            check(width, &unhex(message), 1, expected);
        }
    }
}

/// The CAVP chain of 100,000 digests, each of the three before it. One wrong
/// answer anywhere changes the last.
#[test]
fn cavp_monte_carlo_chain() {
    for (width, (seed, expected)) in WIDTHS.iter().zip(MONTE) {
        let mut seed = unhex(seed);
        for _ in 0..100 {
            let mut last = [seed.clone(), seed.clone(), seed];
            for _ in 0..1000 {
                let next = (width.digest)(&last.concat());
                last.rotate_left(1);
                last[2] = next;
            }
            [_, _, seed] = last;
        }
        assert_eq!(seed, unhex(expected), "{}", width.name);
    }
}

#[test]
fn cavp_messages_in_one_batch() {
    let messages = CAVP_256.map(|(message, _)| unhex(message));
    for path in Sha256BatchBackend::all_available() {
        let mut batch = Sha256Batch::new();
        for message in &messages {
            assert_eq!(batch.push([message.as_slice()]), Ok(()));
        }
        let (digests, count) = batch.finish_reset_with_backend(path).expect("available");
        assert_eq!(count, messages.len());
        for (digest, (_, expected)) in digests.iter().zip(CAVP_256) {
            assert_eq!(digest.as_slice(), unhex(expected), "{}", path.name());
        }
    }
}
