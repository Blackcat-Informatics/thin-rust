<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Changelog

## Unreleased

- Establish the project goals, origin rule and licensing policy.
- Add workspace checks, documentation builds and a per-crate release workflow.
- Define the first two library contracts, compatibility policy and measurements.
- Check source inventories on contribution and run library examples on native
  hosts and WebAssembly. Include Windows path tests for the argument parser.
- Add `thin-rust-hex`, a strict hexadecimal codec that also builds without the
  standard library.
- Add `thin-rust-sha2`, the hash functions SHA-224, SHA-256, SHA-384 and
  SHA-512 for whole messages, streams and batches of short messages.
- Add `thin-rust-crc32`, the checksum of gzip, zip and PNG.
- Add `thin-rust-deflate`, a decoder and an encoder for DEFLATE streams and gzip
  files.
- Allow unsafe code in one declared and checked kernel module of a shipped
  crate, where it is the optimal form and the base path, which WebAssembly
  uses, does the same task without it.
- Compare a released crate with the archive that crates.io serves, and let a
  repeated release pass over an upload that crates.io already accepted.
