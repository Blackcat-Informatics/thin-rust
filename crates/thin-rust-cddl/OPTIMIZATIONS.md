<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-cddl`

## Resources

The schema borrows names and literals and owns bounded expression and field vectors. Limits cap source bytes and total nodes. Paths have at most 32 nodes and each container has at most 64 fields.

## Automatic

Compile once with `Schema::compile`.

## Opt-in

Use definite arrays with a final optional, zero-or-more or one-or-more element. Maps take unsigned, literal text or bare text labels and optional fields. References name earlier rules. Unsupported grammar and overlapping alternatives return source offsets.

## Maximum throughput

Reuse the compiled schema. Map validation tracks seen fields in one word and selects alternatives from the current event.

## Minimum memory

Choose fixed wire storage and bound the schema before compiling. Set the input and work limits for each record.

## Trade-offs

The subset excludes recursive rules, computed keys, indefinite containers and overlapping choices. Wire integers are native CBOR major types zero and one. The validator treats tags as explicit schema nodes.
