<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-allocation

Build an ordered table within a memory account.

For strictly increasing keys, give `OrderedTable::from_sorted` an iterator
with an exact size hint. This lets a nonempty table allocate its slots once.
For unsorted input, reserve the size of the next batch before inserting.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
