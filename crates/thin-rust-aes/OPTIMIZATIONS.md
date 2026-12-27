<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-aes`

This version holds the portable block cipher and has no public operation, so
it states no measurement.

## Automatic

- The cipher works on eight blocks in one pass, as bit planes. A pass costs the same
  for one block and for eight.

## Opt-in

- There is no choice to make.

## Maximum throughput

- Not measured: no public operation reaches the cipher.

## Minimum memory

- No operation allocates. An expanded key takes 960 bytes.

## Trade-offs

- The planes hold no table that secret bytes index, so the time does not depend on
  them. A table would take fewer operations for a single block.
