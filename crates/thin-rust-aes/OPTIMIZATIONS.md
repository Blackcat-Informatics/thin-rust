<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-aes`

This version has the portable form alone and states no measurement.

## Automatic

- The cipher works on sixteen blocks in one pass, as bit planes, and on up to four in a
  pass of its own at the end of a text.
- The hash takes one product of integers for each block, without a table.

## Opt-in

- Make a key once and use it for many messages. `new` expands the key.

## Maximum throughput

- Not measured.

## Minimum memory

- No operation allocates.

## Trade-offs

- Nothing is looked up at a place that depends on secret bytes. A table would take
  fewer operations and show the bytes through the cache.
