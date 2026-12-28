<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-block`

The crate moves message bytes into blocks. The cost of a hash built on it is
that of the compression function of the caller. See the [README](README.md)
for the items.

## Resources

Keep one partial block and a count inline. Feed borrowed fragments through
`absorb_parts` and use its wrapping byte count for a length trailer.

## Automatic

- `absorb` hands whole blocks of its input to the caller where they lie, as
  one slice, and copies only the bytes of an incomplete block.

## Opt-in

Use `buffered_len` to choose the next fragment and `finish_within` for
length padding at the active width. Use `try_finish_within` for a width
read from data. A rejected width or length field changes no byte.
A shorter width reduces bytes sent per callback. It leaves the inline
capacity and the full clearing cost unchanged.

- Give `absorb` or `absorb_within` the largest parts that you have, so that fewer bytes pass
  through the buffer.
- For a message that you hold whole, pad the end in a `SecretBytes` of your
  own with `pad` and `length_block`, and compress the whole blocks from the
  message itself.

## Maximum throughput

The crate has no throughput figure of its own: every operation is a copy or a
fill of at most one block. `thin-rust-sha1`, `thin-rust-sha2` and
`thin-rust-sha3` measure the complete hash functions that call it.

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero.
- A `BlockBuffer<N>` holds `N` bytes and one count. A `SecretArray<T, N>`
  holds `N` elements, so a `SecretBytes<N>` holds `N` bytes.

## Trade-offs

- Overwriting costs one fill of a block each time its bytes are used, and one
  on drop.
- The crate has no unsafe code. It therefore cannot reach the copies that the
  compiler makes of the bytes.
