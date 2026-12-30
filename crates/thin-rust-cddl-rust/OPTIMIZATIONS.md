<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-cddl-rust`

## Resources

The build tool borrows a compiled schema and writes source to a caller-owned formatter. The model borrows text and byte fields from its encoded input.

## Automatic

Pass a compiled schema, root rule, ASCII model name and `core::fmt::Write` destination to `generate`.

## Opt-in

Generate a flat array or an integer-labelled map of required unsigned integers, unsigned ranges, text, bytes, booleans, floats and null. Each generated field name includes its position or label.

## Maximum throughput

Run generation at build time. Generated models use typed derives and preserve unsigned bounds through `Bounded` fields.

## Minimum memory

Write to a bounded formatter if build memory is limited. Discard any partial source on failure.

## Trade-offs

Optional, nested, tagged and choice fields and exact string sizes require schema validation. Generation refuses them with `Error::Unsupported`. The generator checks the model name before emission.
