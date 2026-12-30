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
| Parse a compressed public key | 7.48 (0.81) | 8.35 (0.26) |
| Derive a public key | 26.43 (1.76) | 30.94 (2.33) |
| Sign a message | 39.02 (2.14) | 36.97 (2.35) |
| Verify a message | 77.19 (4.05) | 92.47 (3.56) |

The baseline uses one thread on an AMD Ryzen AI Max+ 395 running
Linux 7.3.8 with 94 GiB of memory. The build uses the default features,
the workspace lockfile, Cargo 1.103.0-nightly (`27b02cce6`) and
rustc 1.103.0-nightly (`47a8f579a`) for `x86_64-unknown-linux-gnu`
with the default target features and bench profile. Each row uses
25 samples after 100 ms of warmup. The spread is large enough that
these figures do not establish a speed difference between curves.

## Timing check

Memcheck of Valgrind 3.25.1 follows undefined bytes and reports each branch and each
address that depends on one. A program marks the 32 bytes of a key as undefined, makes the
key, signs a digest and derives the public key, on each curve. It is a release build for
`x86_64-unknown-linux-musl` with rustc 1.103.0-nightly (`47a8f579a`).

Each curve gives four reports, all of branches: whether the bytes are a valid key, whether
any nonce candidate is valid, and whether `r` or `s` is zero. No address depends on the
key. A control with one branch and one table index on a key byte gives a report for each.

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
