// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The official test vectors, `test_vectors/test_vectors.json` of the BLAKE3
//! repository at commit `f55849f89cd85083c1c9daa2c5de20766f309c00`, SHA-256
//! `dcb91ea8accc77e6d6e632af7cdc1a99a9f3ae78cf648da595c7d064db32f624`.
//!
//! The authors of BLAKE3 made these values. That repository offers them under
//! CC0 1.0 among other licenses, and they are used here under CC0 1.0, which
//! dedicates them to the public domain. Their arrangement in Rust is offered
//! under the licenses above. The package leaves this file out.
//!
//! Byte `i` of every input is `i % 251`.

/// The key of the keyed cases.
pub(crate) const KEY: &[u8; 32] = b"whats the Elvish word for friend";

/// The context of the derivation cases.
pub(crate) const CONTEXT: &str = "BLAKE3 2019-12-27 16:29:52 test vectors context";

/// One input length and the first 131 bytes of its output in each mode.
pub(crate) struct Case {
    pub(crate) len: usize,
    pub(crate) hash: &'static str,
    pub(crate) keyed_hash: &'static str,
    pub(crate) derive_key: &'static str,
}

pub(crate) const CASES: [Case; 35] = [
    Case {
        len: 0,
        hash: "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262e00f03e7b69a\
                     f26b7faaf09fcd333050338ddfe085b8cc869ca98b206c08243a26f5487789e8f660afe6c99e\
                     f9e0c52b92e7393024a80459cf91f476f9ffdbda7001c22e159b402631f277ca96f2defdf107\
                     8282314e763699a31c5363165421cce14d",
        keyed_hash: "92b2b75604ed3c761f9d6f62392c8a9227ad0ea3f09573e783f1498a4ed60d26b18171a2f22a\
                     4b94822c701f107153dba24918c4bae4d2945c20ece13387627d3b73cbf97b797d5e59948c7e\
                     f788f54372df45e45e4293c7dc18c1d41144a9758be58960856be1eabbe22c2653190de560ca\
                     3b2ac4aa692a9210694254c371e851bc8f",
        derive_key: "2cc39783c223154fea8dfb7c1b1660f2ac2dcbd1c1de8277b0b0dd39b7e50d7d905630c8be29\
                     0dfcf3e6842f13bddd573c098c3f17361f1f206b8cad9d088aa4a3f746752c6b0ce6a83b0da8\
                     1d59649257cdf8eb3e9f7d4998e41021fac119deefb896224ac99f860011f73609e6e0e4540f\
                     93b273e56547dfd3aa1a035ba6689d89a0",
    },
    Case {
        len: 1,
        hash: "2d3adedff11b61f14c886e35afa036736dcd87a74d27b5c1510225d0f592e213c3a6cb8bf623\
                     e20cdb535f8d1a5ffb86342d9c0b64aca3bce1d31f60adfa137b358ad4d79f97b47c3d5e79f1\
                     79df87a3b9776ef8325f8329886ba42f07fb138bb502f4081cbcec3195c5871e6c23e2cc97d3\
                     c69a613eba131e5f1351f3f1da786545e5",
        keyed_hash: "6d7878dfff2f485635d39013278ae14f1454b8c0a3a2d34bc1ab38228a80c95b6568c0490609\
                     413006fbd428eb3fd14e7756d90f73a4725fad147f7bf70fd61c4e0cf7074885e92b0e3f1259\
                     78b4154986d4fb202a3f331a3fb6cf349a3a70e49990f98fe4289761c8602c4e6ab1138d31d3\
                     b62218078b2f3ba9a88e1d08d0dd4cea11",
        derive_key: "b3e2e340a117a499c6cf2398a19ee0d29cca2bb7404c73063382693bf66cb06c5827b91bf889\
                     b6b97c5477f535361caefca0b5d8c4746441c57617111933158950670f9aa8a05d791daae10a\
                     c683cbef8faf897c84e6114a59d2173c3f417023a35d6983f2c7dfa57e7fc559ad751dbfb9ff\
                     ab39c2ef8c4aafebc9ae973a64f0c76551",
    },
    Case {
        len: 2,
        hash: "7b7015bb92cf0b318037702a6cdd81dee41224f734684c2c122cd6359cb1ee63d8386b22e2dd\
                     c05836b7c1bb693d92af006deb5ffbc4c70fb44d0195d0c6f252faac61659ef86523aa16517f\
                     87cb5f1340e723756ab65efb2f91964e14391de2a432263a6faf1d146937b35a33621c12d00b\
                     e8223a7f1919cec0acd12097ff3ab00ab1",
        keyed_hash: "5392ddae0e0a69d5f40160462cbd9bd889375082ff224ac9c758802b7a6fd20a9ffbf7efd13e\
                     989a6c246f96d3a96b9d279f2c4e63fb0bdff633957acf50ee1a5f658be144bab0f6f16500de\
                     e4aa5967fc2c586d85a04caddec90fffb7633f46a60786024353b9e5cebe277fcd9514217fee\
                     2267dcda8f7b31697b7c54fab6a939bf8f",
        derive_key: "1f166565a7df0098ee65922d7fea425fb18b9943f19d6161e2d17939356168e6daa59cae1989\
                     2b2d54f6fc9f475d26031fd1c22ae0a3e8ef7bdb23f452a15e0027629d2e867b1bb1e6ab21c7\
                     1297377750826c404dfccc2406bd57a83775f89e0b075e59a7732326715ef912078e213944f4\
                     90ad68037557518b79c0086de6d6f6cdd2",
    },
    Case {
        len: 3,
        hash: "e1be4d7a8ab5560aa4199eea339849ba8e293d55ca0a81006726d184519e647f5b49b82f805a\
                     538c68915c1ae8035c900fd1d4b13902920fd05e1450822f36de9454b7e9996de4900c8e7235\
                     12883f93f4345f8a58bfe64ee38d3ad71ab027765d25cdd0e448328a8e7a683b9a6af8b0af94\
                     fa09010d9186890b096a08471e4230a134",
        keyed_hash: "39e67b76b5a007d4921969779fe666da67b5213b096084ab674742f0d5ec62b9b9142d0fab08\
                     e1b161efdbb28d18afc64d8f72160c958e53a950cdecf91c1a1bbab1a9c0f01def762a77e2e8\
                     545d4dec241e98a89b6db2e9a5b070fc110caae2622690bd7b76c02ab60750a3ea75426a6bb8\
                     803c370ffe465f07fb57def95df772c39f",
        derive_key: "440aba35cb006b61fc17c0529255de438efc06a8c9ebf3f2ddac3b5a86705797f27e2e914574\
                     f4d87ec04c379e12789eccbfbc15892626042707802dbe4e97c3ff59dca80c1e54246b6d0551\
                     54f7348a39b7d098b2b4824ebe90e104e763b2a447512132cede16243484a55a4e40a8579003\
                     8bb0dcf762e8c053cabae41bbe22a5bff7",
    },
    Case {
        len: 4,
        hash: "f30f5ab28fe047904037f77b6da4fea1e27241c5d132638d8bedce9d40494f328f603ba45644\
                     53e06cdcee6cbe728a4519bbe6f0d41e8a14b5b225174a566dbfa61b56afb1e452dc08c804f8\
                     c3143c9e2cc4a31bb738bf8c1917b55830c6e65797211701dc0b98daa1faeaa6ee9e56ab606c\
                     e03a1a881e8f14e87a4acf4646272cfd12",
        keyed_hash: "7671dde590c95d5ac9616651ff5aa0a27bee5913a348e053b8aa9108917fe070116c0acff3f0\
                     d1fa97ab38d813fd46506089118147d83393019b068a55d646251ecf81105f798d76a10ae413\
                     f3d925787d6216a7eb444e510fd56916f1d753a5544ecf0072134a146b2615b42f50c179f56b\
                     8fae0788008e3e27c67482349e249cb86a",
        derive_key: "f46085c8190d69022369ce1a18880e9b369c135eb93f3c63550d3e7630e91060fbd7d8f4258b\
                     ec9da4e05044f88b91944f7cab317a2f0c18279629a3867fad0662c9ad4d42c6f27e5b124da1\
                     7c8c4f3a94a025ba5d1b623686c6099d202a7317a82e3d95dae46a87de0555d727a5df55de44\
                     dab799a20dffe239594d6e99ed17950910",
    },
    Case {
        len: 5,
        hash: "b40b44dfd97e7a84a996a91af8b85188c66c126940ba7aad2e7ae6b385402aa2ebcfdac6c5d3\
                     2c31209e1f81a454751280db64942ce395104e1e4eaca62607de1c2ca748251754ea5bbe8c20\
                     150e7f47efd57012c63b3c6a6632dc1c7cd15f3e1c999904037d60fac2eb9397f2adbe458d7f\
                     264e64f1e73aa927b30988e2aed2f03620",
        keyed_hash: "73ac69eecf286894d8102018a6fc729f4b1f4247d3703f69bdc6a5fe3e0c84616ab199d1f2f3\
                     e53bffb17f0a2209fe8b4f7d4c7bae59c2bc7d01f1ff94c67588cc6b38fa6024886f2c078bfe\
                     09b5d9e6584cd6c521c3bb52f4de7687b37117a2dbbec0d59e92fa9a8cc3240d4432f91757aa\
                     bcae03e87431dac003e7d73574bfdd8218",
        derive_key: "1f24eda69dbcb752847ec3ebb5dd42836d86e58500c7c98d906ecd82ed9ae47f6f48a3f67e4e\
                     43329c9a89b1ca526b9b35cbf7d25c1e353baffb590fd79be58ddb6c711f1a6b60e98620b851\
                     c688670412fcb0435657ba6b638d21f0f2a04f2f6b0bd8834837b10e438d5f4c7c2c71299cf7\
                     586ea9144ed09253d51f8f54dd6bff719d",
    },
    Case {
        len: 6,
        hash: "06c4e8ffb6872fad96f9aaca5eee1553eb62aed0ad7198cef42e87f6a616c844611a30c4e4f3\
                     7fe2fe23c0883cde5cf7059d88b657c7ed2087e3d210925ede716435d6d5d82597a1e52b9553\
                     919e804f5656278bd739880692c94bff2824d8e0b48cac1d24682699e4883389dc4f2faa2eb3\
                     b4db6e39debd5061ff3609916f3e07529a",
        keyed_hash: "82d3199d0013035682cc7f2a399d4c212544376a839aa863a0f4c91220ca7a6dc2ffb3aa05f2\
                     631f0fa9ac19b6e97eb7e6669e5ec254799350c8b8d189e8807800842a5383c4d907c932f344\
                     90aaf00064de8cdb157357bde37c1504d2960034930887603abc5ccb9f5247f79224baff6120\
                     a3c622a46d7b1bcaee02c5025460941256",
        derive_key: "be96b30b37919fe4379dfbe752ae77b4f7e2ab92f7ff27435f76f2f065f6a5f435ae01a1d14b\
                     d5a6b3b69d8cbd35f0b01ef2173ff6f9b640ca0bd4748efa398bf9a9c0acd6a66d9332fdc9b4\
                     7ffe28ba7ab6090c26747b85f4fab22f936b71eb3f64613d8bd9dfabe9bb68da19de78321b48\
                     1e5297df9e40ec8a3d662f3e1479c65de0",
    },
    Case {
        len: 7,
        hash: "3f8770f387faad08faa9d8414e9f449ac68e6ff0417f673f602a646a891419fe66036ef6e6d1\
                     a8f54baa9fed1fc11c77cfb9cff65bae915045027046ebe0c01bf5a941f3bb0f73791d3fc0b8\
                     4370f9f30af0cd5b0fc334dd61f70feb60dad785f070fef1f343ed933b49a5ca0d16a503f599\
                     a365a4296739248b28d1a20b0e2cc8975c",
        keyed_hash: "af0a7ec382aedc0cfd626e49e7628bc7a353a4cb108855541a5651bf64fbb28a7c5035ba0f48\
                     a9c73dabb2be0533d02e8fd5d0d5639a18b2803ba6bf527e1d145d5fd6406c437b79bcaad6c7\
                     bdf1cf4bd56a893c3eb9510335a7a798548c6753f74617bede88bef924ba4b334f8852476d90\
                     b26c5dc4c3668a2519266a562c6c8034a6",
        derive_key: "dc3b6485f9d94935329442916b0d059685ba815a1fa2a14107217453a7fc9f0e66266db2ea7c\
                     96843f9d8208e600a73f7f45b2f55b9e6d6a7ccf05daae63a3fdd10b25ac0bd2e224ce8291f8\
                     8c05976d575df998477db86fb2cfbbf91725d62cb57acfeb3c2d973b89b503c2b60dde85a780\
                     2b69dc1ac2007d5623cbea8cbfb6b181f5",
    },
    Case {
        len: 8,
        hash: "2351207d04fc16ade43ccab08600939c7c1fa70a5c0aaca76063d04c3228eaeb725d6d46ceed\
                     8f785ab9f2f9b06acfe398c6699c6129da084cb531177445a682894f9685eaf836999221d17c\
                     9a64a3a057000524cd2823986db378b074290a1a9b93a22e135ed2c14c7e20c6d045cd00b903\
                     400374126676ea78874d79f2dd7883cf5c",
        keyed_hash: "be2f5495c61cba1bb348a34948c004045e3bd4dae8f0fe82bf44d0da245a060048eb5e68ce6d\
                     ea1eb0229e144f578b3aa7e9f4f85febd135df8525e6fe40c6f0340d13dd09b255ccd5112a94\
                     238f2be3c0b5b7ecde06580426a93e0708555a265305abf86d874e34b4995b788e37a823491f\
                     25127a502fe0704baa6bfdf04e76c13276",
        derive_key: "2b166978cef14d9d438046c720519d8b1cad707e199746f1562d0c87fbd32940f0e2545a9669\
                     3a66654225ebbaac76d093bfa9cd8f525a53acb92a861a98c42e7d1c4ae82e68ab691d510012\
                     edd2a728f98cd4794ef757e94d6546961b4f280a51aac339cc95b64a92b83cc3f26d8af8dfb4\
                     c091c240acdb4d47728d23e7148720ef04",
    },
    Case {
        len: 63,
        hash: "e9bc37a594daad83be9470df7f7b3798297c3d834ce80ba85d6e207627b7db7b1197012b1e7d\
                     9af4d7cb7bdd1f3bb49a90a9b5dec3ea2bbc6eaebce77f4e470cbf4687093b5352f04e4a4570\
                     fba233164e6acc36900e35d185886a827f7ea9bdc1e5c3ce88b095a200e62c10c043b3e9bc6c\
                     b9b6ac4dfa51794b02ace9f98779040755",
        keyed_hash: "bb1eb5d4afa793c1ebdd9fb08def6c36d10096986ae0cfe148cd101170ce37aea05a63d74a84\
                     0aecd514f654f080e51ac50fd617d22610d91780fe6b07a26b0847abb38291058c97474ef6dd\
                     d190d30fc318185c09ca1589d2024f0a6f16d45f11678377483fa5c005b2a107cb9943e5da63\
                     4e7046855eaa888663de55d6471371d55d",
        derive_key: "b6451e30b953c206e34644c6803724e9d2725e0893039cfc49584f991f451af3b89e8ff572d3\
                     da4f4022199b9563b9d70ebb616efff0763e9abec71b550f1371e233319c4c4e74da936ba8e5\
                     bbb29a598e007a0bbfa929c99738ca2cc098d59134d11ff300c39f82e2fce9f7f0fa26645950\
                     3f64ab9913befc65fddc474f6dc1c67669",
    },
    Case {
        len: 64,
        hash: "4eed7141ea4a5cd4b788606bd23f46e212af9cacebacdc7d1f4c6dc7f2511b98fc9cc56cb831\
                     ffe33ea8e7e1d1df09b26efd2767670066aa82d023b1dfe8ab1b2b7fbb5b97592d46ffe3e05a\
                     6a9b592e2949c74160e4674301bc3f97e04903f8c6cf95b863174c33228924cdef7ae47559b1\
                     0b294acd660666c4538833582b43f82d74",
        keyed_hash: "ba8ced36f327700d213f120b1a207a3b8c04330528586f414d09f2f7d9ccb7e68244c26010af\
                     c3f762615bbac552a1ca909e67c83e2fd5478cf46b9e811efccc93f77a21b17a152ebaca1695\
                     733fdb086e23cd0eb48c41c034d52523fc21236e5d8c9255306e48d52ba40b4dac24256460d5\
                     6573d1312319afcf3ed39d72d0bfc69acb",
        derive_key: "a5c4a7053fa86b64746d4bb688d06ad1f02a18fce9afd3e818fefaa7126bf73e9b9493a9befe\
                     be0bf0c9509fb3105cfa0e262cde141aa8e3f2c2f77890bb64a4cca96922a21ead111f6338ad\
                     5244f2c15c44cb595443ac2ac294231e31be4a4307d0a91e874d36fc9852aeb1265c09b6e0cd\
                     a7c37ef686fbbcab97e8ff66718be048bb",
    },
    Case {
        len: 65,
        hash: "de1e5fa0be70df6d2be8fffd0e99ceaa8eb6e8c93a63f2d8d1c30ecb6b263dee0e16e0a4749d\
                     6811dd1d6d1265c29729b1b75a9ac346cf93f0e1d7296dfcfd4313b3a227faaaaf7757cc95b4\
                     e87a49be3b8a270a12020233509b1c3632b3485eef309d0abc4a4a696c9decc6e90454b53b00\
                     0f456a3f10079072baaf7a981653221f2c",
        keyed_hash: "c0a4edefa2d2accb9277c371ac12fcdbb52988a86edc54f0716e1591b4326e72d5e795f46a59\
                     6b02d3d4bfb43abad1e5d19211152722ec1f20fef2cd413e3c22f2fc5da3d73041275be6ede3\
                     517b3b9f0fc67ade5956a672b8b75d96cb43294b9041497de92637ed3f2439225e683910cb3a\
                     e923374449ca788fb0f9bea92731bc26ad",
        derive_key: "51fd05c3c1cfbc8ed67d139ad76f5cf8236cd2acd26627a30c104dfd9d3ff8a82b02e8bd36d8\
                     498a75ad8c8e9b15eb386970283d6dd42c8ae7911cc592887fdbe26a0a5f0bf821cd92986c60\
                     b2502c9be3f98a9c133a7e8045ea867e0828c7252e739321f7c2d65daee4468eb4429efae469\
                     a42763f1f94977435d10dccae3e3dce88d",
    },
    Case {
        len: 127,
        hash: "d81293fda863f008c09e92fc382a81f5a0b4a1251cba1634016a0f86a6bd640de3137d477156\
                     d1fde56b0cf36f8ef18b44b2d79897bece12227539ac9ae0a5119da47644d934d26e74dc3161\
                     45dcb8bb69ac3f2e05c242dd6ee06484fcb0e956dc44355b452c5e2bbb5e2b66e99f5dd443d0\
                     cbcaaafd4beebaed24ae2f8bb672bcef78",
        keyed_hash: "c64200ae7dfaf35577ac5a9521c47863fb71514a3bcad18819218b818de85818ee7a317aaccc\
                     1458f78d6f65f3427ec97d9c0adb0d6dacd4471374b621b7b5f35cd54663c64dbe0b9e2d9563\
                     2f84c611313ea5bd90b71ce97b3cf645776f3adc11e27d135cbadb9875c2bf8d3ae6b02f8a02\
                     06aba0c35bfe42574011931c9a255ce6dc",
        derive_key: "c91c090ceee3a3ac81902da31838012625bbcd73fcb92e7d7e56f78deba4f0c3feeb39743069\
                     66ccb3e3c69c337ef8a45660ad02526306fd685c88542ad00f759af6dd1adc2e50c2b8aac9f0\
                     c5221ff481565cf6455b772515a69463223202e5c371743e35210bbbbabd89651684107fd9fe\
                     493c937be16e39cfa7084a36207c99bea3",
    },
    Case {
        len: 128,
        hash: "f17e570564b26578c33bb7f44643f539624b05df1a76c81f30acd548c44b45efa69faba09142\
                     7f9c5c4caa873aa07828651f19c55bad85c47d1368b11c6fd99e47ecba5820a0325984d74fe3\
                     e4058494ca12e3f1d3293d0010a9722f7dee64f71246f75e9361f44cc8e214a100650db1313f\
                     f76a9f93ec6e84edb7add1cb4a95019b0c",
        keyed_hash: "b04fe15577457267ff3b6f3c947d93be581e7e3a4b018679125eaf86f6a628ecd86bbe0001f1\
                     0bda47e6077b735016fca8119da11348d93ca302bbd125bde0db2b50edbe728a620bb9d3e6f7\
                     06286aedea973425c0b9eedf8a38873544cf91badf49ad92a635a93f71ddfcee1eae536c25d1\
                     b270956be16588ef1cfef2f1d15f650bd5",
        derive_key: "81720f34452f58a0120a58b6b4608384b5c51d11f39ce97161a0c0e442ca022550e7cd651e31\
                     2f0b4c6afb3c348ae5dd17d2b29fab3b894d9a0034c7b04fd9190cbd90043ff65d1657bbc05b\
                     fdecf2897dd894c7a1b54656d59a50b51190a9da44db426266ad6ce7c173a8c0bbe091b75e73\
                     4b4dadb59b2861cd2518b4e7591e4b83c9",
    },
    Case {
        len: 129,
        hash: "683aaae9f3c5ba37eaaf072aed0f9e30bac0865137bae68b1fde4ca2aebdcb12f96ffa7b36dd\
                     78ba321be7e842d364a62a42e3746681c8bace18a4a8a79649285c7127bf8febf125be9de395\
                     86d251f0d41da20980b70d35e3dac0eee59e468a894fa7e6a07129aaad09855f6ad4801512a1\
                     16ba2b7841e6cfc99ad77594a8f2d181a7",
        keyed_hash: "d4a64dae6cdccbac1e5287f54f17c5f985105457c1a2ec1878ebd4b57e20d38f1c9db018541e\
                     ec241b748f87725665b7b1ace3e0065b29c3bcb232c90e37897fa5aaee7e1e8a2ecfcd9b5146\
                     3e42238cfdd7fee1aecb3267fa7f2128079176132a412cd8aaf0791276f6b98ff67359bd8652\
                     ef3a203976d5ff1cd41885573487bcd683",
        derive_key: "938d2d4435be30eafdbb2b7031f7857c98b04881227391dc40db3c7b21f41fc18d72d0f9c1de\
                     5760e1941aebf3100b51d64644cb459eb5d20258e233892805eb98b07570ef2a1787cd48e117\
                     c8d6a63a68fd8fc8e59e79dbe63129e88352865721c8d5f0cf183f85e0609860472b0d6087ce\
                     fdd186d984b21542c1c780684ed6832d8d",
    },
    Case {
        len: 1023,
        hash: "10108970eeda3eb932baac1428c7a2163b0e924c9a9e25b35bba72b28f70bd11a182d27a591b\
                     05592b15607500e1e8dd56bc6c7fc063715b7a1d737df5bad3339c56778957d870eb9717b57e\
                     a3d9fb68d1b55127bba6a906a4a24bbd5acb2d123a37b28f9e9a81bbaae360d58f85e5fc9d75\
                     f7c370a0cc09b6522d9c8d822f2f28f485",
        keyed_hash: "c951ecdf03288d0fcc96ee3413563d8a6d3589547f2c2fb36d9786470f1b9d6e890316d2e6d8\
                     b8c25b0a5b2180f94fb1a158ef508c3cde45e2966bd796a696d3e13efd86259d756387d9becf\
                     5c8bf1ce2192b87025152907b6d8cc33d17826d8b7b9bc97e38c3c85108ef09f013e01c229c2\
                     0a83d9e8efac5b37470da28575fd755a10",
        derive_key: "74a16c1c3d44368a86e1ca6df64be6a2f64cce8f09220787450722d85725dea59c4132644046\
                     61e9e4d955409dfe4ad3aa487871bcd454ed12abfe2c2b1eb7757588cf6cb18d2eccad49e018\
                     c0d0fec323bec82bf1644c6325717d13ea712e6840d3e6e730d35553f59eff5377a9c350bcc1\
                     556694b924b858f329c44ee64b884ef00d",
    },
    Case {
        len: 1024,
        hash: "42214739f095a406f3fc83deb889744ac00df831c10daa55189b5d121c855af71cf8107265ec\
                     daf8505b95d8fcec83a98a6a96ea5109d2c179c47a387ffbb404756f6eeae7883b446b70ebb1\
                     44527c2075ab8ab204c0086bb22b7c93d465efc57f8d917f0b385c6df265e77003b851029674\
                     86ed57db5c5ca170ba441427ed9afa684e",
        keyed_hash: "75c46f6f3d9eb4f55ecaaee480db732e6c2105546f1e675003687c31719c7ba4a78bc838c728\
                     52d4f49c864acb7adafe2478e824afe51c8919d06168414c265f298a8094b1ad813a9b8614ac\
                     abac321f24ce61c5a5346eb519520d38ecc43e89b5000236df0597243e4d2493fd626730e2ba\
                     17ac4d8824d09d1a4a8f57b8227778e2de",
        derive_key: "7356cd7720d5b66b6d0697eb3177d9f8d73a4a5c5e968896eb6a6896843027066c23b601d3dd\
                     fb391e90d5c8eccdef4ae2a264bce9e612ba15e2bc9d654af1481b2e75dbabe615974f1070bb\
                     a84d56853265a34330b4766f8e75edd1f4a1650476c10802f22b64bd3919d246ba20a17558bc\
                     51c199efdec67e80a227251808d8ce5bad",
    },
    Case {
        len: 1025,
        hash: "d00278ae47eb27b34faecf67b4fe263f82d5412916c1ffd97c8cb7fb814b8444f4c4a22b4b39\
                     9155358a994e52bf255de60035742ec71bd08ac275a1b51cc6bfe332b0ef84b409108cda080e\
                     6269ed4b3e2c3f7d722aa4cdc98d16deb554e5627be8f955c98e1d5f9565a9194cad0c4285f9\
                     3700062d9595adb992ae68ff12800ab67a",
        keyed_hash: "357dc55de0c7e382c900fd6e320acc04146be01db6a8ce7210b7189bd664ea69362396b77fdc\
                     0d2634a552970843722066c3c15902ae5097e00ff53f1e116f1cd5352720113a837ab2452caf\
                     bde4d54085d9cf5d21ca613071551b25d52e69d6c81123872b6f19cd3bc1333edf0c52b94de2\
                     3ba772cf82636cff4542540a7738d5b930",
        derive_key: "effaa245f065fbf82ac186839a249707c3bddf6d3fdda22d1b95a3c970379bcb5d31013a1675\
                     09e9066273ab6e2123bc835b408b067d88f96addb550d96b6852dad38e320b9d940f86db74d3\
                     98c770f462118b35d2724efa13da97194491d96dd37c3c09cbef665953f2ee85ec83d88b88d1\
                     1547a6f911c8217cca46defa2751e7f3ad",
    },
    Case {
        len: 2048,
        hash: "e776b6028c7cd22a4d0ba182a8bf62205d2ef576467e838ed6f2529b85fba24a9a60bf800014\
                     10ec9eea6698cd537939fad4749edd484cb541aced55cd9bf54764d063f23f6f1e32e12958ba\
                     5cfeb1bf618ad094266d4fc3c968c2088f677454c288c67ba0dba337b9d91c7e1ba586dc9a5b\
                     c2d5e90c14f53a8863ac75655461cea8f9",
        keyed_hash: "879cf1fa2ea0e79126cb1063617a05b6ad9d0b696d0d757cf053439f60a99dd10173b961cd57\
                     4288194b23ece278c330fbb8585485e74967f31352a8183aa782b2b22f26cdcadb61eed1a5bc\
                     144b8198fbb0c13abbf8e3192c145d0a5c21633b0ef86054f42809df823389ee40811a5910dc\
                     bd1018af31c3b43aa55201ed4edaac74fe",
        derive_key: "7b2945cb4fef70885cc5d78a87bf6f6207dd901ff239201351ffac04e1088a23e2c11a1ebffc\
                     ea4d80447867b61badb1383d842d4e79645d48dd82ccba290769caa7af8eaa1bd78a2a5e6e94\
                     fbdab78d9c7b74e894879f6a515257ccf6f95056f4e25390f24f6b35ffbb74b766202569b1d7\
                     97f2d4bd9d17524c720107f985f4ddc583",
    },
    Case {
        len: 2049,
        hash: "5f4d72f40d7a5f82b15ca2b2e44b1de3c2ef86c426c95c1af0b687952256303096de31d71d74\
                     103403822a2e0bc1eb193e7aecc9643a76b7bbc0c9f9c52e8783aae98764ca468962b5c2ec92\
                     f0c74eb5448d519713e09413719431c802f948dd5d90425a4ecdadece9eb178d80f26efccae6\
                     30734dff63340285adec2aed3b51073ad3",
        keyed_hash: "9f29700902f7c86e514ddc4df1e3049f258b2472b6dd5267f61bf13983b78dd5f9a88abfefdf\
                     a1e00b418971f2b39c64ca621e8eb37fceac57fd0c8fc8e117d43b81447be22d5d8186f8f591\
                     9ba6bcc6846bd7d50726c06d245672c2ad4f61702c646499ee1173daa061ffe15bf45a631e29\
                     46d616a4c345822f1151284712f76b2b0e",
        derive_key: "2ea477c5515cc3dd606512ee72bb3e0e758cfae7232826f35fb98ca1bcbdf27316d8e9e79081\
                     a80b046b60f6a263616f33ca464bd78d79fa18200d06c7fc9bffd808cc4755277a7d5e09da0f\
                     29ed150f6537ea9bed946227ff184cc66a72a5f8c1e4bd8b04e81cf40fe6dc4427ad5678311a\
                     61f4ffc39d195589bdbc670f63ae70f4b6",
    },
    Case {
        len: 3072,
        hash: "b98cb0ff3623be03326b373de6b9095218513e64f1ee2edd2525c7ad1e5cffd29a3f6b0b978d\
                     6608335c09dc94ccf682f9951cdfc501bfe47b9c9189a6fc7b404d120258506341a6d8028573\
                     22fbd20d3e5dae05b95c88793fa83db1cb08e7d8008d1599b6209d78336e24839724c191b2a5\
                     2a80448306e0daa84a3fdb566661a37e11",
        keyed_hash: "044a0e7b172a312dc02a4c9a818c036ffa2776368d7f528268d2e6b5df19177022f302d0529e\
                     4174cc507c463671217975e81dab02b8fdeb0d7ccc7568dd22574c783a76be215441b32e91b9\
                     a904be8ea81f7a0afd14bad8ee7c8efc305ace5d3dd61b996febe8da4f56ca0919359a753321\
                     6e2999fc87ff7d8f176fbecb3d6f34278b",
        derive_key: "050df97f8c2ead654d9bb3ab8c9178edcd902a32f8495949feadcc1e0480c46b3604131bbd6e\
                     3ba573b6dd682fa0a63e5b165d39fc43a625d00207607a2bfeb65ff1d29292152e26b298868e\
                     3b87be95d6458f6f2ce6118437b632415abe6ad522874bcd79e4030a5e7bad2efa90a7a7c67e\
                     93f0a18fb28369d0a9329ab5c24134ccb0",
    },
    Case {
        len: 3073,
        hash: "7124b49501012f81cc7f11ca069ec9226cecb8a2c850cfe644e327d22d3e1cd39a27ae3b79d6\
                     8d89da9bf25bc27139ae65a324918a5f9b7828181e52cf373c84f35b639b7fccbb985b6f2fa5\
                     6aea0c18f531203497b8bbd3a07ceb5926f1cab74d14bd66486d9a91eba99059a98bd1cd2587\
                     6b2af5a76c3e9eed554ed72ea952b603bf",
        keyed_hash: "68dede9bef00ba89e43f31a6825f4cf433389fedae75c04ee9f0cf16a427c95a96d6da3fe985\
                     054d3478865be9a092250839a697bbda74e279e8a9e69f0025e4cfddd6cfb434b1cd9543aaf9\
                     7c635d1b451a4386041e4bb100f5e45407cbbc24fa53ea2de3536ccb329e4eb9466ec37093a4\
                     2cf62b82903c696a93a50b702c80f3c3c5",
        derive_key: "72613c9ec9ff7e40f8f5c173784c532ad852e827dba2bf85b2ab4b76f7079081576288e55264\
                     7a9d86481c2cae75c2dd4e7c5195fb9ada1ef50e9c5098c249d743929191441301c69e1f4850\
                     5a4305ec1778450ee48b8e69dc23a25960fe33070ea549119599760a8a2d28aeca06b8c5e9ba\
                     58bc19e11fe57b6ee98aa44b2a8e6b14a5",
    },
    Case {
        len: 4096,
        hash: "015094013f57a5277b59d8475c0501042c0b642e531b0a1c8f58d2163229e9690289e9409ddb\
                     1b99768eafe1623da896faf7e1114bebeadc1be30829b6f8af707d85c298f4f0ff4d9438aef9\
                     48335612ae921e76d411c3a9111df62d27eaf871959ae0062b5492a0feb98ef3ed4af277f539\
                     5172dbe5c311918ea0074ce0036454f620",
        keyed_hash: "befc660aea2f1718884cd8deb9902811d332f4fc4a38cf7c7300d597a081bfc0bbb64a36edb5\
                     64e01e4b4aaf3b060092a6b838bea44afebd2deb8298fa562b7b597c757b9df4c911c3ca462e\
                     2ac89e9a787357aaf74c3b56d5c07bc93ce899568a3eb17d9250c20f6c5f6c1e792ec9a2dcb7\
                     15398d5a6ec6d5c54f586a00403a1af1de",
        derive_key: "1e0d7f3db8c414c97c6307cbda6cd27ac3b030949da8e23be1a1a924ad2f25b9d78038f7b198\
                     596c6cc4a9ccf93223c08722d684f240ff6569075ed81591fd93f9fff1110b3a75bc67e42601\
                     2e5588959cc5a4c192173a03c00731cf84544f65a2fb9378989f72e9694a6a394a8a30997c2e\
                     67f95a504e631cd2c5f55246024761b245",
    },
    Case {
        len: 4097,
        hash: "9b4052b38f1c5fc8b1f9ff7ac7b27cd242487b3d890d15c96a1c25b8aa0fb99505f91b0b5600\
                     a11251652eacfa9497b31cd3c409ce2e45cfe6c0a016967316c426bd26f619eab5d70af9a418\
                     b845c608840390f361630bd497b1ab44019316357c61dbe091ce72fc16dc340ac3d6e009e050\
                     b3adac4b5b2c92e722cffdc46501531956",
        keyed_hash: "00df940cd36bb9fa7cbbc3556744e0dbc8191401afe70520ba292ee3ca80abbc606db4976cfd\
                     d266ae0abf667d9481831ff12e0caa268e7d3e57260c0824115a54ce595ccc897786d9dcbf49\
                     5599cfd90157186a46ec800a6763f1c59e36197e9939e900809f7077c102f888caaf864b253b\
                     c41eea812656d46742e4ea42769f89b83f",
        derive_key: "aca51029626b55fda7117b42a7c211f8c6e9ba4fe5b7a8ca922f34299500ead8a897f66a400f\
                     ed9198fd61dd2d58d382458e64e100128075fc54b860934e8de2e84170734b06e1d212a11710\
                     0820dbc48292d148afa50567b8b84b1ec336ae10d40c8c975a624996e12de31abbe135d9d159\
                     375739c333798a80c64ae895e51e22f3ad",
    },
    Case {
        len: 5120,
        hash: "9cadc15fed8b5d854562b26a9536d9707cadeda9b143978f319ab34230535833acc61c8fdc11\
                     4a2010ce8038c853e121e1544985133fccdd0a2d507e8e615e611e9a0ba4f47915f49e53d721\
                     816a9198e8b30f12d20ec3689989175f1bf7a300eee0d9321fad8da232ece6efb8e9fd81b42a\
                     d161f6b9550a069e66b11b40487a5f5059",
        keyed_hash: "2c493e48e9b9bf31e0553a22b23503c0a3388f035cece68eb438d22fa1943e209b4dc9209cd8\
                     0ce7c1f7c9a744658e7e288465717ae6e56d5463d4f80cdb2ef56495f6a4f5487f69749af0c3\
                     4c2cdfa857f3056bf8d807336a14d7b89bf62bef2fb54f9af6a546f818dc1e98b9e07f8a5834\
                     da50fa28fb5874af91bf06020d1bf0120e",
        derive_key: "7a7acac8a02adcf3038d74cdd1d34527de8a0fcc0ee3399d1262397ce5817f6055d0cefd84d9\
                     d57fe792d65a278fd20384ac6c30fdb340092f1a74a92ace99c482b28f0fc0ef3b923e56ade2\
                     0c6dba47e49227166251337d80a037e987ad3a7f728b5ab6dfafd6e2ab1bd583a95d9c895ba9\
                     c2422c24ea0f62961f0dca45cad47bfa0d",
    },
    Case {
        len: 5121,
        hash: "628bd2cb2004694adaab7bbd778a25df25c47b9d4155a55f8fbd79f2fe154cff96adaab0613a\
                     6146cdaabe498c3a94e529d3fc1da2bd08edf54ed64d40dcd6777647eac51d8277d70219a969\
                     4334a68bc8f0f23e20b0ff70ada6f844542dfa32cd4204ca1846ef76d811cdb296f65e260227\
                     f477aa7aa008bac878f72257484f2b6c95",
        keyed_hash: "6ccf1c34753e7a044db80798ecd0782a8f76f33563accaddbfbb2e0ea4b2d0240d07e63f1366\
                     7a8d1490e5e04f13eb617aea16a8c8a5aaed1ef6fbde1b0515e3c81050b361af6ead12603299\
                     8290b563e3caddeaebfab592e155f2e161fb7cba939092133f23f9e65245e58ec23457b78a2e\
                     8a125588aad6e07d7f11a85b88d375b72d",
        derive_key: "b07f01e518e702f7ccb44a267e9e112d403a7b3f4883a47ffbed4b48339b3c341a0add0ac032\
                     ab5aaea1e4e5b004707ec5681ae0fcbe3796974c0b1cf31a194740c14519273eedaabec832e8\
                     a784b6e7cfc2c5952677e6c3f2c3914454082d7eb1ce1766ac7d75a4d3001fc89544dd46b514\
                     7382240d689bbbaefc359fb6ae30263165",
    },
    Case {
        len: 6144,
        hash: "3e2e5b74e048f3add6d21faab3f83aa44d3b2278afb83b80b3c35164ebeca2054d742022da6f\
                     dda444ebc384b04a54c3ac5839b49da7d39f6d8a9db03deab32aade156c1c0311e9b3435cde0\
                     ddba0dce7b26a376cad121294b689193508dd63151603c6ddb866ad16c2ee41585d1633a2cea\
                     093bea714f4c5d6b903522045b20395c83",
        keyed_hash: "3d6b6d21281d0ade5b2b016ae4034c5dec10ca7e475f90f76eac7138e9bc8f1dc35754060091\
                     dc5caf3efabe0603c60f45e415bb3407db67e6beb3d11cf8e4f7907561f05dace0c15807f4b5\
                     f389c841eb114d81a82c02a00b57206b1d11fa6e803486b048a5ce87105a686dee041207e095\
                     323dfe172df73deb8c9532066d88f9da7e",
        derive_key: "2a95beae63ddce523762355cf4b9c1d8f131465780a391286a5d01abb5683a1597099e3c6488\
                     aab6c48f3c15dbe1942d21dbcdc12115d19a8b8465fb54e9053323a9178e4275647f1a9927f6\
                     439e52b7031a0b465c861a3fc531527f7758b2b888cf2f20582e9e2c593709c0a44f9c6e0f8b\
                     963994882ea4168827823eef1f64169fef",
    },
    Case {
        len: 6145,
        hash: "f1323a8631446cc50536a9f705ee5cb619424d46887f3c376c695b70e0f0507f18a2cfdd73c6\
                     e39dd75ce7c1c6e3ef238fd54465f053b25d21044ccb2093beb015015532b108313b5829c362\
                     1ce324b8e14229091b7c93f32db2e4e63126a377d2a63a3597997d4f1cba59309cb4af240ba7\
                     0cebff9a23d5e3ff0cdae2cfd54e070022",
        keyed_hash: "9ac301e9e39e45e3250a7e3b3df701aa0fb6889fbd80eeecf28dbc6300fbc539f3c184ca2f59\
                     780e27a576c1d1fb9772e99fd17881d02ac7dfd39675aca918453283ed8c3169085ef4a466b9\
                     1c1649cc341dfdee60e32231fc34c9c4e0b9a2ba87ca8f372589c744c15fd6f985eec15e9813\
                     6f25beeb4b13c4e43dc84abcc79cd4646c",
        derive_key: "379bcc61d0051dd489f686c13de00d5b14c505245103dc040d9e4dd1facab8e5114493d029bd\
                     bd295aaa744a59e31f35c7f52dba9c3642f773dd0b4262a9980a2aef811697e1305d37ba9d8b\
                     6d850ef07fe41108993180cf779aeece363704c76483458603bbeeb693cffbbe5588d1f3535d\
                     cad888893e53d977424bb707201569a8d2",
    },
    Case {
        len: 7168,
        hash: "61da957ec2499a95d6b8023e2b0e604ec7f6b50e80a9678b89d2628e99ada77a5707c321c833\
                     61793b9af62a40f43b523df1c8633cecb4cd14d00bdc79c78fca5165b863893f6d38b02ff723\
                     6c5a9a8ad2dba87d24c547cab046c29fc5bc1ed142e1de4763613bb162a5a538e6ef05ed0519\
                     9d751f9eb58d332791b8d73fb74e4fce95",
        keyed_hash: "b42835e40e9d4a7f42ad8cc04f85a963a76e18198377ed84adddeaecacc6f3fca2f01d5277d6\
                     9bb681c70fa8d36094f73ec06e452c80d2ff2257ed82e7ba348400989a65ee8daa7094ae0933\
                     e3d2210ac6395c4af24f91c2b590ef87d7788d7066ea3eaebca4c08a4f14b9a27644f99084c3\
                     543711b64a070b94f2c9d1d8a90d035d52",
        derive_key: "11c37a112765370c94a51415d0d651190c288566e295d505defdad895dae223730d5a5175a38\
                     841693020669c7638f40b9bc1f9f39cf98bda7a5b54ae24218a800a2116b34665aa95d846d97\
                     ea988bfcb53dd9c055d588fa21ba78996776ea6c40bc428b53c62b5f3ccf200f647a5aae8067\
                     f0ea1976391fcc72af1945100e2a6dcb88",
    },
    Case {
        len: 7169,
        hash: "a003fc7a51754a9b3c7fae0367ab3d782dccf28855a03d435f8cfe74605e781798a8b20534be\
                     1ca9eb2ae2df3fae2ea60e48c6fb0b850b1385b5de0fe460dbe9d9f9b0d8db4435da75c60115\
                     6df9d047f4ede008732eb17adc05d96180f8a73548522840779e6062d643b79478a6e8dbce68\
                     927f36ebf676ffa7d72d5f68f050b119c8",
        keyed_hash: "ed9b1a922c046fdb3d423ae34e143b05ca1bf28b710432857bf738bcedbfa5113c9e28d72fcb\
                     fc020814ce3f5d4fc867f01c8f5b6caf305b3ea8a8ba2da3ab69fabcb438f19ff11f5378ad44\
                     84d75c478de425fb8e6ee809b54eec9bdb184315dc856617c09f5340451bf42fd3270a7b0b65\
                     66169f242e533777604c118a6358250f54",
        derive_key: "554b0a5efea9ef183f2f9b931b7497995d9eb26f5c5c6dad2b97d62fc5ac31d99b20652c016d\
                     88ba2a611bbd761668d5eda3e568e940faae24b0d9991c3bd25a65f770b89fdcadabcb3d1a9c\
                     1cb63e69721cacf1ae69fefdcef1e3ef41bc5312ccc17222199e47a26552c6adc460cf47a723\
                     19cb5039369d0060eaea59d6c65130f1dd",
    },
    Case {
        len: 8192,
        hash: "aae792484c8efe4f19e2ca7d371d8c467ffb10748d8a5a1ae579948f718a2a635fe51a27db04\
                     5a567c1ad51be5aa34c01c6651c4d9b5b5ac5d0fd58cf18dd61a47778566b797a8c67df7b1d6\
                     0b97b19288d2d877bb2df417ace009dcb0241ca1257d62712b6a4043b4ff33f690d849da91ea\
                     3bf711ed583cb7b7a7da2839ba71309bbf",
        keyed_hash: "dc9637c8845a770b4cbf76b8daec0eebf7dc2eac11498517f08d44c8fc00d58a4834464159dc\
                     bc12a0ba0c6d6eb41bac0ed6585cabfe0aca36a375e6c5480c22afdc40785c170f5a6b8a1107\
                     dbee282318d00d915ac9ed1143ad40765ec120042ee121cd2baa36250c618adaf9e27260fda2\
                     f94dea8fb6f08c04f8f10c78292aa46102",
        derive_key: "ad01d7ae4ad059b0d33baa3c01319dcf8088094d0359e5fd45d6aeaa8b2d0c3d4c9e58958553\
                     513b67f84f8eac653aeeb02ae1d5672dcecf91cd9985a0e67f4501910ecba25555395427ccc7\
                     241d70dc21c190e2aadee875e5aae6bf1912837e53411dabf7a56cbf8e4fb780432b0d7fe6ce\
                     c45024a0788cf5874616407757e9e6bef7",
    },
    Case {
        len: 8193,
        hash: "bab6c09cb8ce8cf459261398d2e7aef35700bf488116ceb94a36d0f5f1b7bc3bb2282aa69be0\
                     89359ea1154b9a9286c4a56af4de975a9aa4a5c497654914d279bea60bb6d2cf7225a2fa0ff5\
                     ef56bbe4b149f3ed15860f78b4e2ad04e158e375c1e0c0b551cd7dfc82f1b155c11b6b3ed51e\
                     c9edb30d133653bb5709d1dbd55f4e1ff6",
        keyed_hash: "954a2a75420c8d6547e3ba5b98d963e6fa6491addc8c023189cc519821b4a1f5f03228648fd9\
                     83aef045c2fa8290934b0866b615f585149587dda2299039965328835a2b18f1d63b7e300fc7\
                     6ff260b571839fe44876a4eae66cbac8c67694411ed7e09df51068a22c6e67d6d3dd2cca8ff1\
                     2e3275384006c80f4db68023f24eebba57",
        derive_key: "af1e0346e389b17c23200270a64aa4e1ead98c61695d917de7d5b00491c9b0f12f20a01d6d62\
                     2edf3de026a4db4e4526225debb93c1237934d71c7340bb5916158cbdafe9ac3225476b6ab57\
                     a12357db3abbad7a26c6e66290e44034fb08a20a8d0ec264f309994d2810c49cfba6989d7abb\
                     095897459f5425adb48aba07c5fb3c83c0",
    },
    Case {
        len: 16_384,
        hash: "f875d6646de28985646f34ee13be9a576fd515f76b5b0a26bb324735041ddde49d764c270176\
                     e53e97bdffa58d549073f2c660be0e81293767ed4e4929f9ad34bbb39a529334c57c4a381ffd\
                     2a6d4bfdbf1482651b172aa883cc13408fa67758a3e47503f93f87720a3177325f7823251b85\
                     275f64636a8f1d599c2e49722f42e93893",
        keyed_hash: "9e9fc4eb7cf081ea7c47d1807790ed211bfec56aa25bb7037784c13c4b707b0df9e601b101e4\
                     cf63a404dfe50f2e1865bb12edc8fca166579ce0c70dba5a5c0fc960ad6f3772183416a00bd2\
                     9d4c6e651ea7620bb100c9449858bf14e1ddc9ecd35725581ca5b9160de04060045993d97257\
                     1c3e8f71e9d0496bfa744656861b169d65",
        derive_key: "160e18b5878cd0df1c3af85eb25a0db5344d43a6fbd7a8ef4ed98d0714c3f7e160dc0b1f09ca\
                     a35f2f417b9ef309dfe5ebd67f4c9507995a531374d099cf8ae317542e885ec6f589378864d3\
                     ea98716b3bbb65ef4ab5e0ab5bb298a501f19a41ec19af84a5e6b428ecd813b1a47ed91c9657\
                     c3fba11c406bc316768b58f6802c9e9b57",
    },
    Case {
        len: 31_744,
        hash: "62b6960e1a44bcc1eb1a611a8d6235b6b4b78f32e7abc4fb4c6cdcce94895c47860cc51f2b0c\
                     28a7b77304bd55fe73af663c02d3f52ea053ba43431ca5bab7bfea2f5e9d7121770d88f70ae9\
                     649ea713087d1914f7f312147e247f87eb2d4ffef0ac978bf7b6579d57d533355aa20b8b77b1\
                     3fd09748728a5cc327a8ec470f4013226f",
        keyed_hash: "efa53b389ab67c593dba624d898d0f7353ab99e4ac9d42302ee64cbf9939a4193a7258db2d9c\
                     d32a7a3ecfce46144114b15c2fcb68a618a976bd74515d47be08b628be420b5e830fade7c080\
                     e351a076fbc38641ad80c736c8a18fe3c66ce12f95c61c2462a9770d60d0f77115bbcd3782b5\
                     93016a4e728d4c06cee4505cb0c08a42ec",
        derive_key: "39772aef80e0ebe60596361e45b061e8f417429d529171b6764468c22928e28e9759adeb797a\
                     3fbf771b1bcea30150a020e317982bf0d6e7d14dd9f064bc11025c25f31e81bd78a921db0174\
                     f03dd481d30e93fd8e90f8b2fee209f849f2d2a52f31719a490fb0ba7aea1e09814ee912eba1\
                     11a9fde9d5c274185f7bae8ba85d300a2b",
    },
    Case {
        len: 102_400,
        hash: "bc3e3d41a1146b069abffad3c0d44860cf664390afce4d9661f7902e7943e085e01c59dab908\
                     c04c3342b816941a26d69c2605ebee5ec5291cc55e15b76146e6745f0601156c3596cb75065a\
                     9c57f35585a52e1ac70f69131c23d611ce11ee4ab1ec2c009012d236648e77be9295dd0426f2\
                     9b764d65de58eb7d01dd42248204f45f8e",
        keyed_hash: "1c35d1a5811083fd7119f5d5d1ba027b4d01c0c6c49fb6ff2cf75393ea5db4a7f9dbdd3e1d81\
                     dcbca3ba241bb18760f207710b751846faaeb9dff8262710999a59b2aa1aca298a032d94eacf\
                     adf1aa192418eb54808db23b56e34213266aa08499a16b354f018fc4967d05f8b9d2ad87a727\
                     8337be9693fc638a3bfdbe314574ee6fc4",
        derive_key: "4652cff7a3f385a6103b5c260fc1593e13c778dbe608efb092fe7ee69df6e9c6d83a3e041bc3\
                     a48df2879f4a0a3ed40e7c961c73eff740f3117a0504c2dff4786d44fb17f1549eb0ba585e40\
                     ec29bf7732f0b7e286ff8acddc4cb1e23b87ff5d824a986458dcc6a04ac83969b80637562953\
                     df51ed1a7e90a7926924d2763778be8560",
    },
];
