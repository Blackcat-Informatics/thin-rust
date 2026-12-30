<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Using thin-rust-ecdsa

## Resources

No heap storage is required. Each curve holds 16 KiB of signing table and
4 KiB of verification table. A compact signature takes 64 bytes and a
compressed public key 33. Prepare a public key once for repeated checks.

## Automatic

The crate builds tables of multiples of each curve's base point at compile
time. Signing and public key derivation scan a row of eight points for each
digit. Verification works on public data and shares doublings between the
two scalar multiplications. It uses variable time.

Arithmetic uses four limbs of 64 bits on 64-bit hosts and eight limbs of
32 bits on WebAssembly. The default `std` feature lets SHA-256 select
processor instructions at run time.

## Opt-in

Use `verify_digest` if you already have the SHA-256 digest of the exact
message. Compute or check that digest yourself. Use `verify` for the bytes
of a whole message. Choose the rule for the upper half of `s` according
to the protocol, as the [README](README.md) describes.

## Maximum throughput

Keep a parsed `VerifyingKey` for repeated checks. Parsing a compressed
point recovers a coordinate and checks the point each time. Derive a
signing key's public key once if the caller uses it repeatedly.

Run `make bench CRATE=thin-rust-ecdsa`. Each entry gives the median time
per operation in microseconds, with the median absolute deviation in
parentheses. Verification uses a parsed key and a valid signature.
The key consists of 32 bytes of value 7 and the message of 32 bytes
of value 5.

| Operation | P-256 | secp256k1 |
| --- | ---: | ---: |
| Parse a compressed public key | 8.06 (1.15) | 8.12 (1.24) |
| Derive a public key | 31.83 (5.72) | 31.27 (8.39) |
| Verify a message | 108.4 (6.77) | 112.9 (10.20) |

The baseline uses one thread on an AMD Ryzen AI Max+ 395 running
Linux 7.3.8 with 94 GiB of memory. The build uses the default features,
the workspace lockfile, Cargo 1.103.0-nightly (`27b02cce6`) and
rustc 1.103.0-nightly (`47a8f579a`) for `x86_64-unknown-linux-gnu`
with the default target features and bench profile. Each row uses
25 samples after 100 ms of warmup. The spread is large enough that
these figures do not establish a speed difference between curves.

## Minimum memory

No operation allocates. Store a compressed public key in 33 bytes or
keep its two coordinates in a parsed key. A compact signature takes
64 bytes. Allow room on the stack for the working values and the
overwriting described in the [README](README.md).

## Trade-offs

Each curve uses 16 KiB for 256 points in the signing table and 4 KiB for
64 points in the verification table. Sharing a signing table between
two adjacent digits saves half the table space at the cost of four
additional doublings per multiplication.
