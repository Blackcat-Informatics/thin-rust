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
- Add `thin-rust-blake3`, the hash function BLAKE3 with its keyed, key
  derivation and extended output modes, for whole messages, streams, batches
  and trees over the caller's workers.
- Add `thin-rust-crc32`, the checksum of gzip, zip and PNG.
- Add `thin-rust-deflate`, a decoder and an encoder for DEFLATE streams and gzip
  files.
- Add `thin-rust-xxh64`, the hash of Zstandard checksums and Parquet Bloom
  filters, for whole slices and streams under any seed.
- Add `thin-rust-fnv`, the hash FNV-1a with 64 bits at run time and at compile
  time.
- Add `thin-rust-mix`, integer mixers and repeatable streams of words and
  numbers for test data.
- Add the macro `debug_non_exhaustive!` in `thin-rust-error` 0.1.1. It
  implements `Debug` for a type from the fields the caller lists and marks
  that others are left out. The release adds a macro and breaks no caller of
  0.1.0, and before 1.0 such an addition is a patch release.
- Allow unsafe code in one declared and checked kernel module of a shipped
  crate, where it is the optimal form and the base path, which WebAssembly
  uses, does the same task without it.
- Compare a released crate with the archive that crates.io serves, and let a
  repeated release pass over an upload that crates.io already accepted.
