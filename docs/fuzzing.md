<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Fuzz targets

A fuzz target gives arbitrary bytes to a reader of untrusted input and checks what
must hold for every input. A crate has its target in `crates/<name>/fuzz`. That folder
is a crate of its own, outside the workspace, and is never published.

## What a target checks

The checks of a crate stand once, in `tests/fuzz_check/mod.rs`. Two callers use
them:

- the fuzz target, with the inputs that libFuzzer finds. The fuzz crate names the
  file as its library;
- `tests/fuzz_corpus.rs`, with fixed inputs, in the ordinary gate.

`thin-rust-zstd` states its checks in both files. A check covers these points where
they apply to the crate:

- No input makes the reader panic, abort or run without end.
- The same bytes give the same result or the same refusal each time.
- A reader of chunks gives one result for every division of the input, and it agrees
  with the reader of the whole input.
- The output stays within the limit of the caller.
- An operation that promises to change nothing on a refusal leaves the output as it was.

A check compares the results of one crate with each other. It does not see a fault that
all of them share, such as a checksum that no reader compares. The published vectors and
the tests of refusals cover those.

Keep each input that a run finds as a named test of the crate, in its shortest form.

## Run a target

Install `cargo-fuzz` and a nightly toolchain. Run this command in the folder of the
crate:

```sh
cargo fuzz run read -- -max_total_time=300 -max_len=8192
```

The name of the target is in the table. The folders `corpus` and `artifacts` stay out
of the repository. When a dependency of the crate changes, refresh `fuzz/Cargo.lock`
with `cargo metadata` in the `fuzz` folder.

## Crates with a target

| Crate | Target | Input |
| --- | --- | --- |
| `thin-rust-cbor` | `read` | One CBOR item, and a sequence in chunks, in each profile. This also covers the reader of `thin-rust-cbor-core`. |
| `thin-rust-deflate` | `decode` | Raw DEFLATE and gzip, whole and in chunks, and zlib as a whole |
| `thin-rust-ecdsa` | `verify` | A public key, a signature and a message on each curve, and a signature in DER on P-384 and P-521 |
| `thin-rust-ed25519` | `verify` | A public key, a signature and a message |
| `thin-rust-json` | `read` | A JSON document, whole and in chunks |
| `thin-rust-zstd` | `decode` | A Zstandard frame |

## Readers without a target

These crates read input that can come from outside, and have no fuzz target:
`thin-rust-args`, `thin-rust-arrow-ipc`, `thin-rust-base64`, `thin-rust-binary`,
`thin-rust-cbor-typed`, `thin-rust-cddl`, `thin-rust-delimited`, `thin-rust-glob`,
`thin-rust-hex`, `thin-rust-json-pointer`, `thin-rust-markdown`, `thin-rust-mime`,
`thin-rust-mime-transfer`, `thin-rust-org`, `thin-rust-parquet`,
`thin-rust-quoted-printable`, `thin-rust-regex`, `thin-rust-time`, `thin-rust-toml` and
`thin-rust-x509`.

## Crates that need no target

These crates have no unsafe code and read no untrusted input format:
`thin-rust-block`, `thin-rust-byte-search`, `thin-rust-cbor-derive`,
`thin-rust-cddl-rust`, `thin-rust-error`, `thin-rust-fnv`, `thin-rust-frame`,
`thin-rust-gcd`, `thin-rust-hmac`, `thin-rust-md5`, `thin-rust-mix`,
`thin-rust-multiset`, `thin-rust-sha3`, `thin-rust-xxh64` and `thin-rust-yaml`.

These crates read no input format and have unsafe code. It is in a named module, and in
`thin-rust-alloc-probe`, a development tool, at the root of the library:
`thin-rust-aes`, `thin-rust-alloc-probe`, `thin-rust-allocation`, `thin-rust-blake3`,
`thin-rust-crc32`, `thin-rust-fixed-hash`, `thin-rust-par`, `thin-rust-sha1`,
`thin-rust-sha2`, `thin-rust-stack` and `thin-rust-testkit`. Their tests compare each
kernel with its portable form where it has one. A fuzz target of arbitrary bytes adds
little to that comparison.
