<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-cbor-typed`

## Resources

The typed layer uses no allocator. Definite text and byte strings borrow the input. The default helpers inherit the fixed wire storage bounds.

## Automatic

`from_slice` and `to_slice` use the default `Fixed` storage.

## Opt-in

Use `Bounded` for an inclusive unsigned range and `Tagged` for an explicit tag. A conversion outside the destination range returns `Kind::Range`.

## Maximum throughput

Decode selected fields directly from a reader. Keep typed array data in its original byte order until access.

## Minimum memory

Borrow an RFC 8746 array for random access. Use the wire reader for unbounded collections.

## Trade-offs

Borrowed strings require definite lengths. Fixed array decoding requires a definite element count and a default element value. Raw numeric bits retain NaN payloads.
