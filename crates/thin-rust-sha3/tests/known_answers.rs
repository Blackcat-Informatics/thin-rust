// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Published answers, at once and in parts.
//!
//! Every expected value is copied from a publication of NIST:
//!
//! * `FIPS_202_*`: the example values for FIPS 202 (Cryptographic Standards
//!   and Guidelines), for the empty message and for the message of 1600 bits,
//!   200 bytes `A3`.
//! * `EXAMPLE_*`: the output of the same two messages from `shake128_msg0.pdf`,
//!   `shake128_msg1600.pdf`, `shake256_msg0.pdf` and `shake256_msg1600.pdf`.
//! * `CAVP_*`: the byte-oriented test vectors of the Cryptographic Algorithm
//!   Validation Program, `sha-3bytetestvectors.zip` with the SHA-256
//!   `cd07701af2e47f5cc889d642528b4bf11f8b6eb55797c7307a96828ed8d8fc8c` and
//!   `shakebytetestvectors.zip` with the SHA-256
//!   `debfebc3157b3ceea002b84ca38476420389a3bf7e97dc5f53ea4689a16de4c7`.
//!
//! The lengths are those around the end of a block of each function. Each
//! message is absorbed and each output read at once and in pieces of one byte,
//! of one byte less than the rate, of the rate and of one byte more.

#![forbid(unsafe_code)]

use thin_rust_hex::decode;
use thin_rust_sha3::{Sha3, Shake};

/// SHA3-224, SHA3-256, SHA3-384 and SHA3-512 of the empty message.
const FIPS_202_EMPTY: [&str; 4] = [
    "6b4e03423667dbb73b6e15454f0eb1abd4597f9a1b078e3f5b5a6bc7",
    "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a",
    "0c63a75b845e4f7d01107d852e4c2485c51a50aaaa94fc61995e71bbee983a2a\
     c3713831264adb47fb6bd1e058d5f004",
    "a69f73cca23a9ac5c8b567dc185a756e97c982164fe25859e0d1dcc1475c80a6\
     15b2123af1f5f94c11e3e9402c3ac558f500199d95b6d3e301758586281dcd26",
];

/// The same four of 200 bytes `A3`.
const FIPS_202_1600: [&str; 4] = [
    "9376816aba503f72f96ce7eb65ac095deee3be4bf9bbc2a1cb7e11e0",
    "79f38adec5c20307a98ef76e8324afbfd46cfd81b22e3973c65fa1bd9de31787",
    "1881de2ca7e41ef95dc4732b8f5f002b189cc1e42b74168ed1732649ce1dbcdd\
     76197a31fd55ee989f2d7050dd473e8f",
    "e76dfad22084a8b1467fcf2ffa58361bec7628edf5f3fdc0e4805dc48caeeca8\
     1b7c13c30adf52a3659584739a2df46be589c51ca1a4a8416df6545a1ce8ba00",
];

/// SHA3-224: messages of 0, 1, 143 and 144 bytes from `SHA3_224ShortMsg.rsp`, then the
/// 289 bytes of the first case of `SHA3_224LongMsg.rsp`.
const CAVP_224: [(&str, &str); 5] = [
    (
        "",
        "6b4e03423667dbb73b6e15454f0eb1abd4597f9a1b078e3f5b5a6bc7",
    ),
    (
        "01",
        "488286d9d32716e5881ea1ee51f36d3660d70f0db03b3f612ce9eda4",
    ),
    (
        "0eef947f1e4f01cdb5481ca6eaa25f2caca4c401612888fecef52e283748c8dfc7b47259322c1f4f985f\
         98f6ad44c13117f51e0517c0974d6c7b78af7419bcce957b8bc1db8801c5e280312ef78d6aa47a9cb98b\
         866aaec3d5e26392dda6bbde3fece8a0628b30955b55f03711a8e1eb9e409a7cf84f56c8d0d0f8b9ba18\
         4c778fae90dc0f5c3329cb86dcf743bbae",
        "98ec52c21cb988b1434b1653dd4ac806d118de6af1bb471c16577c34",
    ),
    (
        "e65de91fdcb7606f14dbcfc94c9c94a57240a6b2c31ed410346c4dc011526559e44296fc988cc589de2d\
         c713d0e82492d4991bd8c4c5e6c74c753fc09345225e1db8d565f0ce26f5f5d9f404a28cf00bd655a5fe\
         04edb682942d675b86235f235965ad422ba5081a21865b8209ae81763e1c4c0cccbccdaad539cf773413\
         a50f5ff1267b9238f5602adc06764f775d3c",
        "26ec9df54d9afe11710772bfbeccc83d9d0439d3530777c81b8ae6a3",
    ),
    (
        "31c82d71785b7ca6b651cb6c8c9ad5e2aceb0b0633c088d33aa247ada7a594ff4936c023251319820a9b\
         19fc6c48de8a6f7ada214176ccdaadaeef51ed43714ac0c8269bbd497e46e78bb5e58196494b2471b168\
         0e2d4c6dbd249831bd83a4d3be06c8a2e903933974aa05ee748bfe6ef359f7a143edf0d4918da916bd6f\
         15e26a790cff514b40a5da7f72e1ed2fe63a05b8149587bea05653718cc8980eadbfeca85b7c9c286dd0\
         40936585938be7f98219700c83a9443c2856a80ff46852b26d1b1edf72a30203cf6c44a10fa6eaf19201\
         73cedfb5c4cf3ac665b37a86ed02155bbbf17dc2e786af9478fe0889d86c5bfa85a242eb0854b1482b7b\
         d16f67f80bef9c7a628f05a107936a64273a97b0088b0e515451f916b5656230a12ba6dc78",
        "aab23c9e7fb9d7dacefdfd0b1ae85ab1374abff7c4e3f7556ecae412",
    ),
];

/// SHA3-256: messages of 0, 1, 135 and 136 bytes from `SHA3_256ShortMsg.rsp`, then the
/// 273 bytes of the first case of `SHA3_256LongMsg.rsp`.
const CAVP_256: [(&str, &str); 5] = [
    (
        "",
        "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a",
    ),
    (
        "e9",
        "f0d04dd1e6cfc29a4460d521796852f25d9ef8d28b44ee91ff5b759d72c1e6d6",
    ),
    (
        "b1f6076509938432145bb15dbe1a7b2e007934be5f753908b50fd24333455970a7429f2ffbd28bd6fe18\
         04c4688311f318fe3fcd9f6744410243e115bcb00d7e039a4fee4c326c2d119c42abd2e8f4155a444726\
         43704cc0bc72403b8a8ab0fd4d68e04a059d6e5ed45033b906326abb4eb4147052779bad6a03b55ca5bd\
         8b140e131bed2dfada",
        "f82d9602b231d332d902cb6436b15aef89acc591cb8626233ced20c0a6e80d7a",
    ),
    (
        "56ea14d7fcb0db748ff649aaa5d0afdc2357528a9aad6076d73b2805b53d89e73681abfad26bee6c0f3d\
         20215295f354f538ae80990d2281be6de0f6919aa9eb048c26b524f4d91ca87b54c0c54aa9b54ad02171\
         e8bf31e8d158a9f586e92ffce994ecce9a5185cc80364d50a6f7b94849a914242fcb73f33a86ecc83c34\
         03630d20650ddb8cd9c4",
        "4beae3515ba35ec8cbd1d94567e22b0d7809c466abfbafe9610349597ba15b45",
    ),
    (
        "b1caa396771a09a1db9bc20543e988e359d47c2a616417bbca1b62cb02796a888fc6eeff5c0b5c3d5062\
         fcb4256f6ae1782f492c1cf03610b4a1fb7b814c057878e1190b9835425c7a4a0e182ad1f91535ed2a35\
         033a5d8c670e21c575ff43c194a58a82d4a1a44881dd61f9f8161fc6b998860cbe4975780be93b6f8798\
         0bad0a99aa2cb7556b478ca35d1f3746c33e2bb7c47af426641cc7bbb3425e2144820345e1d0ea5b7da2\
         c3236a52906acdc3b4d34e474dd714c0c40bf006a3a1d889a632983814bbc4a14fe5f159aa89249e7c73\
         8b3b73666bac2a615a83fd21ae0a1ce7352ade7b278b587158fd2fabb217aa1fe31d0bda532720455980\
         15a8ae4d8cec226fefa58daa05500906c4d85e7567",
        "cb5648a1d61c6c5bdacd96f81c9591debc3950dcf658145b8d996570ba881a05",
    ),
];

/// SHA3-384: messages of 0, 1, 103 and 104 bytes from `SHA3_384ShortMsg.rsp`, then the
/// 209 bytes of the first case of `SHA3_384LongMsg.rsp`.
const CAVP_384: [(&str, &str); 5] = [
    (
        "",
        "0c63a75b845e4f7d01107d852e4c2485c51a50aaaa94fc61995e71bbee983a2ac3713831264adb47fb6b\
         d1e058d5f004",
    ),
    (
        "80",
        "7541384852e10ff10d5fb6a7213a4a6c15ccc86d8bc1068ac04f69277142944f4ee50d91fdc56553db06\
         b2f5039c8ab7",
    ),
    (
        "6c36147652e71b560becbca1e7656c81b4f70bece26321d5e55e67a3db9d89e26f2f2a38fd0f289bf7fa\
         22c2877e38d9755412794cef24d7b855303c332e0cb5e01aa50bb74844f5e345108d6811d5010978038b\
         699ffaa370de8473f0cda38b89a28ed6cabaf6",
        "b1319192df11faa00d3c4b068becc8f1ba3b00e0d1ff1f93c11a3663522fdb92ab3cca389634687c632e\
         0a4b5a26ce92",
    ),
    (
        "92c41d34bd249c182ad4e18e3b856770766f1757209675020d4c1cf7b6f7686c8c1472678c7c412514e6\
         3eb9f5aee9f5c9d5cb8d8748ab7a5465059d9cbbb8a56211ff32d4aaa23a23c86ead916fe254cc6b2bff\
         7a9553df1551b531f95bb41cbbc4acddbd372921",
        "71307eec1355f73e5b726ed9efa1129086af81364e30a291f684dfade693cc4bc3d6ffcb7f3b4012a219\
         76ff9edcab61",
    ),
    (
        "5fe35923b4e0af7dd24971812a58425519850a506dfa9b0d254795be785786c319a2567cbaa5e35bcf8f\
         e83d943e23fa5169b73adc1fcf8b607084b15e6a013df147e46256e4e803ab75c110f77848136be7d806\
         e8b2f868c16c3a90c14463407038cb7d9285079ef162c6a45cedf9c9f066375c969b5fcbcda37f02aacf\
         f4f31cded3767570885426bebd9eca877e44674e9ae2f0c24cdd0e7e1aaf1ff2fe7f80a1c4f5078eb34c\
         d4f06fa94a2d1eab5806ca43fd0f06c60b63d5402b95c70c21ea65a151c5cfaf8262a46be3c722264b",
        "3054d249f916a6039b2a9c3ebec1418791a0608a170e6d36486035e5f92635eaba98072a85373cb54e2a\
         e3f982ce132b",
    ),
];

/// SHA3-512: messages of 0, 1, 71 and 72 bytes from `SHA3_512ShortMsg.rsp`, then the
/// 145 bytes of the first case of `SHA3_512LongMsg.rsp`.
const CAVP_512: [(&str, &str); 5] = [
    (
        "",
        "a69f73cca23a9ac5c8b567dc185a756e97c982164fe25859e0d1dcc1475c80a615b2123af1f5f94c11e3\
         e9402c3ac558f500199d95b6d3e301758586281dcd26",
    ),
    (
        "e5",
        "150240baf95fb36f8ccb87a19a41767e7aed95125075a2b2dbba6e565e1ce8575f2b042b62e29a04e944\
         0314a821c6224182964d8b557b16a492b3806f4c39c1",
    ),
    (
        "b0de0430c200d74bf41ea0c92f8f28e11b68006a884e0d4b0d884533ee58b38a438cc1a75750b6434f46\
         7e2d0cd9aa4052ceb793291b93ef83fd5d8620456ce1aff2941b3605a4",
        "9e9e469ca9226cd012f5c9cc39c96adc22f420030fcee305a0ed27974e3c802701603dac873ae4476e9c\
         3d57e55524483fc01adaef87daa9e304078c59802757",
    ),
    (
        "0ce9f8c3a990c268f34efd9befdb0f7c4ef8466cfdb01171f8de70dc5fefa92acbe93d29e2ac1a5c2979\
         129f1ab08c0e77de7924ddf68a209cdfa0adc62f85c18637d9c6b33f4ff8",
        "b018a20fcf831dde290e4fb18c56342efe138472cbe142da6b77eea4fce52588c04c808eb32912faa345\
         245a850346faec46c3a16d39bd2e1ddb1816bc57d2da",
    ),
    (
        "664ef2e3a7059daf1c58caf52008c5227e85cdcb83b4c59457f02c508d4f4f69f826bd82c0cffc5cb6a9\
         7af6e561c6f96970005285e58f21ef6511d26e709889a7e513c434c90a3cf7448f0caeec7114c747b2a0\
         758a3b4503a7cf0c69873ed31d94dbef2b7b2f168830ef7da3322c3d3e10cafb7c2c33c83bbf4c46a31d\
         a90cff3bfd4ccc6ed4b310758491eeba603a76",
        "e5825ff1a3c070d5a52fbbe711854a440554295ffb7a7969a17908d10163bfbe8f1d52a676e8a0137b56\
         a11cdf0ffbb456bc899fc727d14bd8882232549d914e",
    ),
];

/// `SHAKE128`: messages of 0, 167, 168, 169 and 336 bytes from
/// `SHAKE128ShortMsg.rsp`, then the 337 bytes of the first case of
/// `SHAKE128LongMsg.rsp`, each with its output.
const CAVP_SHAKE128: [(&str, &str); 6] = [
    ("", "7f9c2ba4e88f827d616045507605853e"),
    (
        "18636f702f216b1b9302e59d82192f4e002f82d526c3f04cbd4f9b9f0bcd2535ed7a67d326da66bdf7fc\
         821ef0fff1a905d56c81e4472856863908d104301133ad111e39552cd542ef78d9b35f20419b893f4a93\
         aee848e9f86ae3fd53d27fea7fb1fc69631fa0f3a5ff51267785086ab4f682d42baf394b3b6992e9a0bb\
         58a38ce0692df9bbaf183e18523ee1352c5fad817e0c04a3e1c476be7f5e92f482a6fb29cd4bbf09ea",
        "b7b9db481898f888e5ee4ed629859844",
    ),
    (
        "5d9ff9fe63c328ddbe0c865ac6ba605c52a14ee8e4870ba320ce849283532f2551959e74cf1a54c8b30e\
         d75dd92e076637e4ad5213b3574e73d6640bd6245bc121378174dccdaa769e6e4f2dc650e1166c775d0a\
         982021c0b160fe9438098e86b6cdc786f2a6d1ef68751551f7e99773daa28598d9961002c0b47ab511c8\
         707df69f9b32796b723bf7685251d2c0d08567ad4e8540ddcc1b8a1a01f6c92aaaadcaf42301d9e53463",
        "f50af2684408915871948779a14c147c",
    ),
    (
        "38c0be76e7b60f262f1499e328e0519f864bbb9d134d00345d8942d0ab762c3936c0cd1896eca6b77b3c\
         01089dd285e9f61708a62e5ea4bf57c50decda5c215fb18ac149d7ace09ffdfed91e7fbf068d96908e42\
         cf1e7ee7bc001c7ee9e378a311e44311923de4681f24c92eb5f0fb13d07ef679ded3b733f402168dc050\
         568dbf97fb79afe8db994874783e27ad8d040ba8e75343c6762c6793a42247eee5a6216b908817f5edbb\
         df",
        "e4786ad8f2ea9c8e420a6f50b5feec9a",
    ),
    (
        "5d8f84b2f208b58a68e88ce8efb543a8404f0ec0c9805c760ad359d13faab84d3f8bb1d2a4bb45e72c0e\
         c9245ffda2e572f94e466cffa44b876d5c5ed914d1ff338e06b74ad1e74d1405d23d759356661b7f3b03\
         a7f7c2dc0d2c2dbe3d60822803408d472b752424ea76af1d79a0e7920388dde0c1903e9364b8d6d7b3b7\
         5430754b4d6b91cd83d5740866aab34bdbd0f1bd3dc504f1a1d753ba5f938241ce7f52544e0cc2018cc6\
         7b6401ce6abdbc8aafc5629bb643730fa3daced8f425787d61069910073ac760c631876fe81d1127034a\
         544820ad3aa51cbf2d904f8cda936c063561a8a0bd0b1f1801777394630fb6f11cb68a588000861283a2\
         dc9d7d2739ff2ae5ed5af5304cc176cd544a39a99064c1cb3b6bcc88a97ad9f6e381e8a3929781861e91\
         f73516d3ee59d3661b5f584b4b717d0fa7a54da03674ac5fa36d3d76412a826c4c8445f7720337119198",
        "b4813895ae01b43c9d9ed85a8b03aaf4",
    ),
    (
        "a6fe00064257aa318b621c5eb311d32bb8004c2fa1a969d205d71762cc5d2e633907992629d1b69d9557\
         ff6d5e8deb454ab00f6e497c89a4fea09e257a6fa2074bd818ceb5981b3e3faefd6e720f2d1edd9c5e4a\
         5c51e5009abf636ed5bca53fe159c8287014a1bd904f5c8a7501625f79ac81eb618f478ce21cae6664ac\
         ffb30572f059e1ad0fc2912264e8f1ca52af26c8bf78e09d75f3dd9fc734afa8770abe0bd78c90cc2ff4\
         48105fb16dd2c5b7edd8611a62e537db9331f5023e16d6ec150cc6e706d7c7fcbfff930c7281831fd5c4\
         aff86ece57ed0db882f59a5fe403105d0592ca38a081fed84922873f538ee774f13b8cc09bd0521db437\
         4aec69f4bae6dcb66455822c0b84c91a3474ffac2ad06f0a4423cd2c6a49d4f0d6242d6a1890937b5d98\
         35a5f0ea5b1d01884d22a6c1718e1f60b3ab5e232947c76ef70b344171083c688093b5f1475377e30698\
         63",
        "3109d9472ca436e805c6b3db2251a9bc",
    ),
];

/// `SHAKE256`: messages of 0, 135, 136, 137 and 272 bytes from
/// `SHAKE256ShortMsg.rsp`, then the 273 bytes of the first case of
/// `SHAKE256LongMsg.rsp`, each with its output.
const CAVP_SHAKE256: [(&str, &str); 6] = [
    (
        "",
        "46b9dd2b0ba88d13233b3feb743eeb243fcd52ea62b81b82b50c27646ed5762f",
    ),
    (
        "362f1eb00b37a9613b1ae82b90452579d42f8b1f9ede95f86badc6cdf04c9b79af08be4bc94d7cac1369\
         79026b92a2d44d2b642ea1431b47d75fce61367919f171486a007cc271d19de0d1c4c6a11c7a2251fe3a\
         ee0bb8938a7dd043d0eb0758a4768c95cc9f6f1703075839487879b47c29c10b2c3e5326ac8f363c65aa\
         4ef76f1b8bd363eb60",
        "c6ce60c1852ea780ed845aac4ca6a30e09f5c0064c9675865178717cfeb1dc97",
    ),
    (
        "d8f12b97f81d47aebbfb7314ff04172cf2be71c3778e238bcccdeecb691fbd542b00e5b7b1a0abb507f1\
         07f781fea700ea7e375fdea9e029754a0ea62216774bda3c59e8783d022360fe9625621c0d93e27f7bc0\
         3632942150716f019d048a752ccc0f93139c55df0f4aaa066a0550cf22e8c54e47d0475ba56b9842a392\
         ffbc6bd98f1e4b64abd1",
        "e2e1c432dd07c2ee89a78f31211c92eeb5306c4fa4db93c4e5cd43080d6079e4",
    ),
    (
        "a10d05d7e51e75dc150f640ec4722837220b86df2a3580ca1c826ec22ea250977e8663634cc4f212663e\
         6f22e3ffc2a81465e194b885a1356fcbcc0072e1738d80d285e21c70a1f4f5f3296ba6e298a69f3715ff\
         63be4850f5be6cb68cdba5948e3b94dbbce82989aa75b97073e55139aac849a894a71c2294a2776ce658\
         8fb59007b8d796f434da6e",
        "02f17bf86dc7b7f9c3fb96e4b3a10ca574cd0f8dedda50f3dda8008ce9e8fec9",
    ),
    (
        "104fefe89f08d15d36a2233f42a7defa917c5ad2642e06cac56d5cc51ad914ecfb7d984f4199b9cf5fa5\
         a03bf69207b9a353a9681c9cf6437bea0c49d9c3e3db1f3fc76519c70c40cc1dfdd70a9c150943c272cf\
         9eeb861f485f10100c8f4a3e259c6470501932782512225ba64d70b219cf9d5013a21d25d6d65062dcc6\
         b3deb49d58b90d18933f118df70ff42c807ccc851233a34a221eca56b38971ef858475488988794a975d\
         3894633a19c1ae2f05e9b9c0756affd3cfe823ccf29228f60fa7e025bc39a79943325126409460926b05\
         7a3fb28a1b098b938872883804fd2bc245d7fd6d29bcda6ca6198f2eff6ea7e03ef78133de8ba65fc8c4\
         5a688160719fa1e7646d878ea44c4b5c2e16f48b",
        "46293a63c235750d58a24edca5ba637b96cae74325c6c8122c4155c0d15805e6",
    ),
    (
        "dc5a100fa16df1583c79722a0d72833d3bf22c109b8889dbd35213c6bfce205813edae3242695cfd9f59\
         b9a1c203c1b72ef1a5423147cb990b5316a85266675894e2644c3f9578cebe451a09e58c53788fe77a9e\
         850943f8a275f830354b0593a762bac55e984db3e0661eca3cb83f67a6fb348e6177f7dee2df40c43226\
         02f094953905681be3954fe44c4c902c8f6bba565a788b38f13411ba76ce0f9f6756a2a2687424c5435a\
         51e62df7a8934b6e141f74c6ccf539e3782d22b5955d3baf1ab2cf7b5c3f74ec2f9447344e937957fd7f\
         0bdfec56d5d25f61cde18c0986e244ecf780d6307e313117256948d4230ebb9ea62bb302cfe80d7dfeba\
         bc4a51d7687967ed5b416a139e974c005fff507a96",
        "2bac5716803a9cda8f9e84365ab0a681327b5ba34fdedfb1c12e6e807f45284b",
    ),
];

/// `SHAKE256VariableOut.rsp`: outputs of 135, 136, 137 and 250 bytes, the first
/// case of each length.
const CAVP_SHAKE256_OUT: [(&str, &str); 4] = [
    (
        "8d8001e2c096f1b88e7c9224a086efd4797fbf74a8033a2d422a2b6b8f6747e4",
        "2e975f6a8a14f0704d51b13667d8195c219f71e6345696c49fa4b9d08e9225d3d39393425152c97e71dd\
         24601c11abcfa0f12f53c680bd3ae757b8134a9c10d429615869217fdd5885c4db174985703a6d6de94a\
         667eac3023443a8337ae1bc601b76d7d38ec3c34463105f0d3949d78e562a039e4469548b609395de5a4\
         fd43c46ca9fd6ee29a",
    ),
    (
        "dc886df3f69c49513de3627e9481db5871e8ee88eb9f99611541930a8bc885e0",
        "00648afbc5e651649db1fd82936b00dbbc122fb4c877860d385c4950d56de7e096d613d7a3f27ed8f263\
         34b0ccc1407b41dccb23dfaa529818d1125cd5348092524366b85fabb97c6cd1e6066f459bcc566da87e\
         c9b7ba36792d118ac39a4ccef6192bbf3a54af18e57b0c146101f6aeaa822bc4b4c9708b09f0b3bab41b\
         cce964d999d1107bd7c2",
    ),
    (
        "8d8001e2c096f1b88e7c9224a086efd4797fbf74a8033a2d422a2b6b8f6747e4",
        "2e975f6a8a14f0704d51b13667d8195c219f71e6345696c49fa4b9d08e9225d3d39393425152c97e71dd\
         24601c11abcfa0f12f53c680bd3ae757b8134a9c10d429615869217fdd5885c4db174985703a6d6de94a\
         667eac3023443a8337ae1bc601b76d7d38ec3c34463105f0d3949d78e562a039e4469548b609395de5a4\
         fd43c46ca9fd6ee29ada5e",
    ),
    (
        "dc886df3f69c49513de3627e9481db5871e8ee88eb9f99611541930a8bc885e0",
        "00648afbc5e651649db1fd82936b00dbbc122fb4c877860d385c4950d56de7e096d613d7a3f27ed8f263\
         34b0ccc1407b41dccb23dfaa529818d1125cd5348092524366b85fabb97c6cd1e6066f459bcc566da87e\
         c9b7ba36792d118ac39a4ccef6192bbf3a54af18e57b0c146101f6aeaa822bc4b4c9708b09f0b3bab41b\
         cce964d999d1107bd7c27af989ebe1e104a35478df362ec4c9628f5ea29cc1164b92960d42068a59b1dd\
         cb8875722ed59df36ea654d97b6bf39e5075121ec93f8a8ea6ee5d923997ae8a9d4c315a3d074e3ff83d\
         fa26490f0f5b00a3cc3f110f0f761eaac885a3d1eee302014191733bf77b4d58cca49258897d6460",
    ),
];

/// The 512 output bytes of `shake128_msg0.pdf`.
const EXAMPLE_128_0: &str = "\
    7f9c2ba4e88f827d616045507605853ed73b8093f6efbc88eb1a6eacfa66ef263cb1eea988004b93103cfb0a\
    eefd2a686e01fa4a58e8a3639ca8a1e3f9ae57e235b8cc873c23dc62b8d260169afa2f75ab916a58d9749188\
    35d25e6a435085b2badfd6dfaac359a5efbb7bcc4b59d538df9a04302e10c8bc1cbf1a0b3a5120ea17cda7cf\
    ad765f5623474d368ccca8af0007cd9f5e4c849f167a580b14aabdefaee7eef47cb0fca9767be1fda69419df\
    b927e9df07348b196691abaeb580b32def58538b8d23f87732ea63b02b4fa0f4873360e2841928cd60dd4cee\
    8cc0d4c922a96188d032675c8ac850933c7aff1533b94c834adbb69c6115bad4692d8619f90b0cdf8a7b9c26\
    4029ac185b70b83f2801f2f4b3f70c593ea3aeeb613a7f1b1de33fd75081f592305f2e4526edc09631b10958\
    f464d889f31ba010250fda7f1368ec2967fc84ef2ae9aff268e0b1700affc6820b523a3d917135f2dff2ee06\
    bfe72b3124721d4a26c04e53a75e30e73a7a9c4a95d91c55d495e9f51dd0b5e9d83c6d5e8ce803aa62b8d654\
    db53d09b8dcff273cdfeb573fad8bcd45578bec2e770d01efde86e721a3f7c6cce275dabe6e2143f1af18da7\
    efddc4c7b70b5e345db93cc936bea323491ccb38a388f546a9ff00dd4e1300b9b2153d2041d205b443e41b45\
    a653f2a5c4492c1add544512dda2529833462b71a41a45be97290b6f";

/// The 512 output bytes of `shake128_msg1600.pdf`.
const EXAMPLE_128_1600: &str = "\
    131ab8d2b594946b9c81333f9bb6e0ce75c3b93104fa3469d3917457385da037cf232ef7164a6d1eb448c890\
    8186ad852d3f85a5cf28da1ab6fe3438171978467f1c05d58c7ef38c284c41f6c2221a76f12ab1c040826602\
    50802294fb87180213fdef5b0ecb7df50ca1f8555be14d32e10f6edcde892c09424b29f597afc270c904556b\
    fcb47a7d40778d390923642b3cbd0579e60908d5a000c1d08b98ef933f806445bf87f8b009ba9e94f7266122\
    ed7ac24e5e266c42a82fa1bbefb7b8db0066e16a85e0493f07df4809aec084a593748ac3dde5a6d7aae1e8b6\
    e5352b2d71efbb47d4caeed5e6d633805d2d323e6fd81b4684b93a2677d45e7421c2c6aea259b855a698fd7d\
    13477a1fe53e5a4a6197dbec5ce95f505b520bcd9570c4a8265a7e01f89c0c002c59bfec6cd4a5c109258953\
    ee5ee70cd577ee217af21fa70178f0946c9bf6ca8751793479f6b537737e40b6ed28511d8a2d7e73eb75f8da\
    ac912ff906e0ab955b083bac45a8e5e9b744c8506f37e9b4e749a184b30f43eb188d855f1b70d71ff3e50c53\
    7ac1b0f8974f0fe1a6ad295ba42f6aec74d123a7abedde6e2c0711cab36be5acb1a5a11a4b1db08ba6982efc\
    cd716929a7741cfc63aa4435e0b69a9063e880795c3dc5ef3272e11c497a91acf699fefee206227a44c9fb35\
    9fd56ac0a9a75a743cff6862f17d7259ab075216c0699511643b6439";

/// The 512 output bytes of `shake256_msg0.pdf`.
const EXAMPLE_256_0: &str = "\
    46b9dd2b0ba88d13233b3feb743eeb243fcd52ea62b81b82b50c27646ed5762fd75dc4ddd8c0f200cb05019d\
    67b592f6fc821c49479ab48640292eacb3b7c4be141e96616fb13957692cc7edd0b45ae3dc07223c8e92937b\
    ef84bc0eab862853349ec75546f58fb7c2775c38462c5010d846c185c15111e595522a6bcd16cf86f3d12210\
    9e3b1fdd943b6aec468a2d621a7c06c6a957c62b54dafc3be87567d677231395f6147293b68ceab7a9e0c58d\
    864e8efde4e1b9a46cbe854713672f5caaae314ed9083dab4b099f8e300f01b8650f1f4b1d8fcf3f3cb53fb8\
    e9eb2ea203bdc970f50ae55428a91f7f53ac266b28419c3778a15fd248d339ede785fb7f5a1aaa96d313eacc\
    890936c173cdcd0fab882c45755feb3aed96d477ff96390bf9a66d1368b208e21f7c10d04a3dbd4e360633e5\
    db4b602601c14cea737db3dcf722632cc77851cbdde2aaf0a33a07b373445df490cc8fc1e4160ff118378f11\
    f0477de055a81a9eda57a4a2cfb0c83929d310912f729ec6cfa36c6ac6a75837143045d791cc85eff5b21932\
    f23861bcf23a52b5da67eaf7baae0f5fb1369db78f3ac45f8c4ac5671d85735cdddb09d2b1e34a1fc066ff4a\
    162cb263d6541274ae2fcc865f618abe27c124cd8b074ccd516301b91875824d09958f341ef274bdab0bae31\
    6339894304e35877b0c28a9b1fd166c796b9cc258a064a8f57e27f2a";

/// The 512 output bytes of `shake256_msg1600.pdf`.
const EXAMPLE_256_1600: &str = "\
    cd8a920ed141aa0407a22d59288652e9d9f1a7ee0c1e7c1ca699424da84a904d2d700caae7396ece96604440\
    577da4f3aa22aeb8857f961c4cd8e06f0ae6610b1048a7f64e1074cd629e85ad7566048efc4fb500b486a330\
    9a8f26724c0ed628001a1099422468de726f1061d99eb9e93604d5aa7467d4b1bd6484582a384317d7f47d75\
    0b8f5499512bb85a226c4243556e696f6bd072c5aa2d9b69730244b56853d16970ad817e213e470618178001\
    c9fb56c54fefa5fee67d2da524bb3b0b61ef0e9114a92cdbb6cccb98615cfe76e3510dd88d1cc28ff9928751\
    2f24bfafa1a76877b6f37198e3a641c68a7c42d45fa7acc10dae5f3cefb7b735f12d4e589f7a456e78c0f5e4\
    c4471fffa5e4fa0514ae974d8c2648513b5db494cea847156d277ad0e141c24c7839064cd08851bc2e7ca109\
    fd4e251c35bb0a04fb05b364ff8c4d8b59bc303e25328c09a882e952518e1a8ae0ff265d61c465896973d749\
    0499dc639fb8502b39456791b1b6ec5bcc5d9ac36a6df622a070d43fed781f5f149f7b62675e7d1a4d6dec48\
    c1c7164586eae06a51208c0b791244d307726505c3ad4b26b6822377257aa152037560a739714a3ca79bd605\
    547c9b78dd1f596f2d4f1791bc689a0e9b799a37339c04275733740143ef5d2b58b96a363d4e08076a1a9d78\
    46436e4dca5728b6f760eef0ca92bf0be5615e96959d767197a0beeb";

/// The piece lengths for a rate: a byte, the three around the rate and the
/// whole.
fn pieces(rate: usize) -> [usize; 5] {
    [1, rate - 1, rate, rate + 1, usize::MAX]
}

fn unhex(digits: &str) -> Vec<u8> {
    decode(digits).unwrap_or_else(|error| unreachable!("{error}"))
}

fn sha3<const OUT: usize>(message: &[u8], expected: &str) {
    let expected = unhex(expected);
    let label = format!("SHA3-{} of {} bytes", OUT * 8, message.len());
    assert_eq!(Sha3::<OUT>::digest(message)[..], expected, "{label}");
    for piece in pieces(Sha3::<OUT>::BLOCK_LEN) {
        let mut hasher = Sha3::<OUT>::new();
        for part in message.chunks(piece) {
            hasher.update(part);
        }
        assert_eq!(hasher.finalize()[..], expected, "{label} by {piece}");
    }
}

fn shake<const SECURITY: usize>(message: &[u8], expected: &str) {
    let expected = unhex(expected);
    let label = format!("SHAKE{SECURITY} of {} bytes", message.len());
    let mut out = vec![0; expected.len()];
    Shake::<SECURITY>::digest(message, &mut out);
    assert_eq!(out, expected, "{label}");
    for piece in pieces(Shake::<SECURITY>::BLOCK_LEN) {
        let mut sponge = Shake::<SECURITY>::new();
        for part in message.chunks(piece) {
            sponge.update(part);
        }
        let mut reader = sponge.finalize();
        out.fill(0);
        for part in out.chunks_mut(piece) {
            reader.squeeze(part);
        }
        assert_eq!(out, expected, "{label} by {piece}");
    }
}

#[test]
fn nist_example_values_of_the_hash_functions() {
    for (message, [a, b, c, d]) in [
        (Vec::new(), FIPS_202_EMPTY),
        (vec![0xa3; 200], FIPS_202_1600),
    ] {
        sha3::<28>(&message, a);
        sha3::<32>(&message, b);
        sha3::<48>(&message, c);
        sha3::<64>(&message, d);
    }
}

#[test]
fn nist_example_values_of_the_extendable_output_functions() {
    let long = [0xa3; 200];
    shake::<128>(b"", EXAMPLE_128_0);
    shake::<128>(&long, EXAMPLE_128_1600);
    shake::<256>(b"", EXAMPLE_256_0);
    shake::<256>(&long, EXAMPLE_256_1600);
}

#[test]
fn cavp_messages_around_the_end_of_a_block() {
    macro_rules! each {
        ($check:ident::<$n:literal>, $vectors:ident) => {
            for (message, expected) in $vectors {
                $check::<$n>(&unhex(message), expected);
            }
        };
    }
    each!(sha3::<28>, CAVP_224);
    each!(sha3::<32>, CAVP_256);
    each!(sha3::<48>, CAVP_384);
    each!(sha3::<64>, CAVP_512);
    each!(shake::<128>, CAVP_SHAKE128);
    each!(shake::<256>, CAVP_SHAKE256);
}

#[test]
fn cavp_outputs_around_the_end_of_a_block() {
    for (message, expected) in CAVP_SHAKE256_OUT {
        shake::<256>(&unhex(message), expected);
    }
}
