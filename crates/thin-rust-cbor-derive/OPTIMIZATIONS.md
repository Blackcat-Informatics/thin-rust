<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-cbor-derive`

## Resources

Expansion runs in the Rust compiler. Generated methods use the caller's wire storage and one local per field. No syntax library or runtime dependency is linked by the macro crate.

## Automatic

Add `#[derive(Encode, Decode)]` and select `#[cbor(array)]` for named fields in declaration order, `#[cbor(map)]` for named fields with integer labels or `#[cbor(index)]` for a unit enum.

## Opt-in

A record may declare one borrowing lifetime. Duplicate labels, conflicting representations, unlabelled map fields and unsupported shapes are compile errors.

## Maximum throughput

Map encoders emit labels in numeric order. Map decoders accept either order when the wire profile permits it.

## Minimum memory

Use arrays when positions are stable. Use numeric labels when field order can vary.

## Trade-offs

Arrays and maps have definite lengths and require every declared field. The derive refuses generic parameters other than one lifetime. Changing an array field position changes its meaning.
