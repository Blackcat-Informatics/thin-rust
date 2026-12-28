<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-block

The partial block of a hash function. It keeps the bytes of an incomplete block
between the parts of a message and overwrites what it held. It pads the end of
a message for a Merkle–Damgård hash such as SHA-1 or SHA-2
([FIPS 180-4](https://doi.org/10.6028/NIST.FIPS.180-4) §5.1 and §6), and gives
a sponge, whose block length is its rate, the block to pad itself. It computes
no hash: the compression function, the permutation and the encoding of a length
belong to the caller.

The crate has no dependency, needs `core` only, allocates nothing and contains
no unsafe code.

```toml
[dependencies]
thin-rust-block = "0.1"
```

## Example

```rust
use thin_rust_block::BlockBuffer;

let mut blocks = Vec::new();
let mut buffer = BlockBuffer::<64>::new();
for part in [b"ab".as_slice(), b"c"] {
    buffer.absorb(part, |whole| blocks.extend_from_slice(whole));
}
buffer.finish(&24_u64.to_be_bytes(), |whole| blocks.extend_from_slice(whole));
assert_eq!(blocks[..4], *b"abc\x80");
assert_eq!(blocks[56..], 24_u64.to_be_bytes());
```

## Items

Use `BlockBuffer::absorb_parts` for borrowed fragments. Keep the
returned byte count for a wrapping 64-bit length trailer.

| Item | Contract |
| --- | --- |
| `BlockBuffer<N>` | `absorb` hands over whole blocks of `N` bytes and keeps the rest; `finish` hands over the padded end; `clear` discards. |
| `absorb_within`, `block_mut` | The same buffer for a block length given as a value, at most `N`: `absorb_within` hands over whole blocks of that length, and `block_mut` gives the caller the last one to pad. Both require `len` above the count of bytes held. |
| `pad` | Writes the marker `0x80`, zeros and the length behind the message bytes of a block, and answers whether the length needs a further block. |
| `length_block` | Writes a block of zeros with the length at its end. |
| `SecretArray<T, N>` | An array of `N` elements that is overwritten with `T::default()`, zero for an integer, on drop. |
| `SecretBytes<N>` | Its byte form, `SecretArray<u8, N>`. |

Read `buffered_len()` to plan a fragment without exposing any bytes.
Use `finish_within` with the width passed to `absorb_within`. A zero width,
a width above capacity or at most the filled count, or a length field
longer than the block causes a panic. Use `try_finish_within` to receive
`FinishError` before the buffer or callback sees a change.

## Cost

No operation allocates. A buffer holds `N` bytes and a count. `absorb` copies
only the bytes that do not fill a block.

The code is written to keep the stores that overwrite the bytes: the array
goes through `black_box` and a compiler fence follows. `black_box` is best
effort and does not bind the compiler. Copies that the compiler makes in
registers or on the stack are out of reach, and the crate does not promise
that no trace of a message stays in memory.
