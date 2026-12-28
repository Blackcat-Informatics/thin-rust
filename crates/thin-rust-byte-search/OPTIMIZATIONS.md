<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# First-match byte search

## Resources

Borrow a byte slice to find the first delimiter or member of a reusable byte class. Uses constant working space and allocates nothing.

## Automatic

Each search stops at the first match. The input length bounds the work.

## Opt-in

Use `find_byte_in` when a caller defines the byte class. Build its table once
and borrow it for repeated searches.

## Maximum throughput

Use `find_byte` or `find_byte2` when the delimiter has one or two possible
values. These operations compare the bytes directly.

## Minimum memory

The single-byte and two-byte searches take the needles by value. The class
search borrows the membership table and uses no other buffer.

## Trade-offs

The same forward search runs on native hosts and WebAssembly. Each call
returns one match. To find the next match, pass the remaining slice and
account for its starting offset.
