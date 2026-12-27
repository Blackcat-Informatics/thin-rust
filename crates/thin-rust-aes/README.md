<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-aes

Authenticated encryption with AES-256 in GCM and GCM-SIV. `Aes256Gcm` and `Aes256GcmSiv` encrypt
a buffer in place and decrypt it if its tag matches. A failed opening clears the
buffer. The portable form runs in time independent of the key and the text. x86-64 and
64-bit Arm use the instructions of the processor where it has them.

Never use one nonce twice with a key.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
