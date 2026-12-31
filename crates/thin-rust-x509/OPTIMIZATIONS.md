<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-x509`

See the [README](README.md) for the items and what they refuse.

## Resources

No allocation. A `Certificate` is a fixed number of slices and small values on the
stack, and it borrows from the input. The input is at most 16 KiB for a
certificate and 8 certificates for a chain.

## Automatic

- The size of the input is checked before its first byte is read.
- The structure has a fixed depth and the reader does not recurse.
- Each level is walked once. Each extension is then compared with the ones
  before it, which is at most 496 comparisons of identifiers.

## Opt-in

- Keep the `Certificate` and read its fields again without another parse. Its
  accessors return stored values.
- Read the names and statements once and keep what you need. `attributes`,
  `subject_alt_names` and `qc_statements` walk and check their bytes on each iteration.
- Pass a chain to `read_chain` and store what the visitor needs in place, with no
  list of certificates.

## Maximum throughput

No time has been measured for this crate, so none is stated.

## Minimum memory

Hold the DER bytes once. Every slice and text that the reader returns points into
them.

## Trade-offs

- The names, times and extensions are checked in every parse, also when the
  caller needs only the key.
- There are no vector kernels. The crate has no unsafe code.
