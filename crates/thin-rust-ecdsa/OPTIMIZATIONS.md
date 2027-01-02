<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Using thin-rust-ecdsa

## Resources

No heap storage is required. P-256 and secp256k1 each hold 16 KiB of
signing table and 4 KiB of verification table. P-384 holds 3 KiB of
verification table and P-521 4.5 KiB. A compact signature takes 64 bytes
and a compressed public key 33. Prepare a public key once for repeated
checks.

## Automatic

The crate builds tables of multiples of each curve's base point at compile
time. Signing and public key derivation scan a row of eight points for each
digit. Verification works on public data and shares doublings between the
two scalar multiplications. It uses variable time.

Arithmetic over P-256 and secp256k1 uses four limbs of 64 bits on 64-bit
hosts and eight limbs of 32 bits on WebAssembly. The default `std` feature
lets each hash select processor instructions at run time.

Verification over P-384 and P-521 uses the same digits and shared
doublings. The crate builds 32 odd multiples of each base point at compile
time and 8 odd multiples of the key for each signature. One Montgomery
multiplication serves both curves, over 6 and 9 limbs of 64 bits or 12 and
18 limbs of 32 bits.

## Opt-in

Use `verify_digest` if you already have the digest of the exact message:
SHA-256 for P-256 and secp256k1, SHA-384 for P-384 and SHA-512 for P-521.
Compute or check that digest yourself. Use `verify` for the bytes
of a whole message. Choose the rule for the upper half of `s` according
to the protocol, as the [README](README.md) describes.

## Maximum throughput

Keep a parsed `VerifyingKey` for repeated checks. Parsing a compressed
point recovers a coordinate and checks the point each time. Parsing an
uncompressed point of P-384 or P-521 only checks it. Derive a signing
key's public key once if the caller uses it repeatedly.

Run `make bench CRATE=thin-rust-ecdsa`. Each entry gives the median time
per operation in microseconds, with the median absolute deviation in
parentheses. Verification uses a parsed key and a valid signature.
The key consists of 32 bytes of value 7 and the message of 32 bytes
of value 5.

| Operation | P-256 | secp256k1 |
| --- | ---: | ---: |
| Parse a compressed public key | 9.78 (0.66) | 8.75 (0.18) |
| Derive a public key | 42.95 (6.17) | 33.74 (2.69) |
| Sign a message | 48.67 (2.69) | 43.06 (2.03) |
| Verify a message | 108.9 (5.46) | 76.06 (5.33) |

The baseline uses one thread on an AMD Ryzen AI Max+ 395 running
Linux 7.3.8 with 94 GiB of memory. The build uses the default features,
the workspace lockfile, Cargo 1.103.0-nightly (`27b02cce6`) and
rustc 1.103.0-nightly (`47a8f579a`) for `x86_64-unknown-linux-gnu`
with the default target features and bench profile. Each row uses
25 samples after 100 ms of warmup. Other work loaded the host during
the run, so an idle host gives lower figures and a small difference
between curves is not established. Verification over secp256k1 splits
each scalar in two halves, which halves its doublings.

The curves that are verified only use a key and a signature of OpenSSL
over a message of 9 bytes, from `tests/support/openssl.rs`.

| Operation | P-384 | P-521 |
| --- | ---: | ---: |
| Parse an uncompressed public key | 0.40 (0.04) | 0.73 (0.04) |
| Verify a message | 328.2 (11.67) | 916.9 (95.21) |

These two rows come from a later run of the same command on the same
host and toolchain, also under other load. In that run verification over
P-256 took 78.03 (9.22).

### Timing check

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
64 bytes. An uncompressed key takes 97 bytes on P-384 and 133 on P-521,
and a signature of two integers 96 and 132. Allow room on the stack for
the working values and the overwriting described in the
[README](README.md).

## Trade-offs

Each curve uses 16 KiB for 256 points in the signing table and 4 KiB for
64 points in the verification table. Sharing a signing table between
two adjacent digits saves half the table space at the cost of four
additional doublings per multiplication.

The table of P-384 or P-521 holds 32 points. A table of 64 points takes
twice the space and saves about 5 of the 48 additions of the base point
in a verification over P-384.
