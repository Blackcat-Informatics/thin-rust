<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-time`

A read is one pass over the text. A write fills a fixed array on the stack and
copies the bytes in use. See the [README](README.md) for the items.

## Resources

No allocation. Each value is a few integers that copy. The caller holds the
output buffer, and `Instant::MAX_TEXT_LEN` bytes hold every text.

## Automatic

- The calendar counts leap years by arithmetic, with no table and no loop
  over years. It walks at most twelve months.
- A read stops at the first fault.
- The day of a leap second is computed only for a second of 60.

## Opt-in

- Keep one `[u8; Instant::MAX_TEXT_LEN]` and reuse it for each write.
- Compare and sort `Instant` values rather than texts with different offsets.
- Use `parse_date` where the text holds no time.

## Maximum throughput

Run `make bench CRATE=thin-rust-time` to repeat the measurements. Each figure is
the median of 11 batches of 200,000 calls, after one batch to warm up. The benchmark reads
`1996-12-19T16:39:57.123456789-08:00` to an instant, writes that instant, and
converts a day number to a date and back. Rust 1.103.0 nightly `47a8f579a`,
x86-64 Linux, Ryzen AI Max+ 395, load average near 30 during the run.

| Operation | Median ns | Min to max ns |
| --- | ---: | ---: |
| Read 35 bytes to an instant | 51.7 | 35.8 to 64.5 |
| Write 30 bytes | 52.6 | 40.2 to 59.7 |
| Day number to date and back | 21.2 | 16.3 to 24.9 |

These figures carry the spread of a loaded host and have no comparison with
another implementation.

## Minimum memory

Store an `Instant`, or a `Date` where there is no time, rather than its text.

## Trade-offs

- An `Instant` drops the offset and the second of 60. Keep the
  `DateTime` for the local fields and the offset. Keep the text itself where its
  exact bytes matter.
- The crate has no unsafe code and no vector kernels.
