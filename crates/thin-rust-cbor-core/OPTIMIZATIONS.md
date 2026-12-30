<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-cbor-core`

## Resources

`Fixed<D, K, B, H>` holds arrays inline for each stack and scratch store. Size depth, key records, bytes and hash slots separately. `Kind::Workspace` reports exhausted scratch. `Kind::Output` reports a short destination.

## Automatic

Use `Reader::<Fixed>::new` and `Writer::<Fixed>::new` for complete items.

## Opt-in

Set `Options` limits independently of buffer sizes. A failed slice write has no committed length. Discard its bytes.

## Maximum throughput

Use `read_unsigned` and `write_unsigned` for long integer arrays. Validation skips complete groups of 32 same-width unsigned integers within array boundaries. A failed group leaves the scalar reader in charge of the first refusal.

## Minimum memory

Direct a large standalone string to `Fragments`. A split sequence record needs space for all its bytes.

## Trade-offs

Fixed arrays occupy space even on scalar input. Large limits can exceed a small stack. A split record can require a larger byte store than the same record delivered whole.
