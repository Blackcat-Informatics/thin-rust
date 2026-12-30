<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-cbor`

Reading is one pass over the input. Strings are borrowed. The cost beyond
that pass comes from map keys, which are compared by value. See the
[README](README.md) for the items.

## Resources

Borrow every string from the input. Without maps, storage grows with nesting alone. Map keys take storage under a bound that the caller sets. No nesting grows the call stack, and a declared length reserves nothing.

## Automatic

- A map whose keys arrive in ascending order costs one comparison for each
  key. Key order here is the bytewise order of the encoded key.
- Up to eight keys in another order are compared one by one. Beyond that a hash
  table holds them, at most half full. A key that visits many slots, or meets
  several unequal keys with its own hash, moves the map to a binary radix tree.
  A search of the tree visits at most one branch for each bit of the new key, so
  no choice of keys makes the time quadratic.
- A key that is a scalar or a definite string in its shortest form stays in
  the input, unless it is a negative zero or a NaN with its sign set. In the
  deterministic profile every other key stays in place too, until such a float
  comes. Otherwise a tagged item, an array, a map or an indefinite string is
  copied once in its deterministic form.
- The deterministic writer sorts the pairs of a map only when they are out of
  order, and it knows without another comparison when they are in order. The
  sort copies the content of that map once and does not recurse with the
  nesting. It orders pairs by eight bytes of each key after the prefix that all
  keys share, and reads a key again only where those are equal.
- An indefinite array, map or string holds one byte for its definite head. The
  deterministic writer moves the content only when 24 or more items or bytes
  need a longer head.

## Opt-in

- Send map keys in ascending order to the deterministic writer.
- Append to a buffer that you keep with `encode_into`. The writer reserves
  space as the output grows, so a buffer with enough capacity is never moved.
- Use `Profile::Structural` where another program judges validity. A
  structural writer keeps no keys. A structural reader stops comparing keys
  at the first failure.

## Maximum throughput

Run `make bench CRATE=thin-rust-cbor` to repeat the measurements. Each figure
is the median of 11 batches of 20 ms. `validate` and `write` use the general
profile. Records are 1000 maps of four pairs. The key maps have 10,000 text
keys of 12 bytes. The integers stand in one indefinite array.

Rust 1.101.0, x86-64 Linux, Ryzen AI Max+ 395, load average near 47 during the
run.

| Input | Bytes | Validate MB/s | Write MB/s | Write deterministic MB/s |
| --- | ---: | ---: | ---: | ---: |
| Records | 79,723 | 188 | 182 | 146 |
| Ascending keys | 140,003 | 213 | 206 | 189 |
| Descending keys | 140,003 | 138 | 152 | 106 |
| Shuffled keys | 140,003 | 122 | 140 | 89 |
| Integers | 31,235 | 210 | 149 | 130 |

These figures carry the spread of a loaded host and have no comparison with
another implementation.

## Minimum memory

On a 64-bit host an open array, map or tag takes 32 bytes. An open map takes a
further record of fixed size, and each of its keys takes 24 bytes and any copy
of its deterministic form. The table adds 16 to 32 bytes for each key, and the
tree in its place 48 bytes. The deterministic writer adds 16 bytes for each pair
of an open map. A sort takes 16 bytes more for each pair, and as much again for
pairs whose keys agree in the eight bytes compared first.

`Limits::work` bounds the keys: each costs 16 bytes and the length of its
deterministic encoding, on every target. Actual storage is a small multiple of
that charge. Lower `Limits::depth` and `Limits::work` for input that you do not
trust.

## Trade-offs

- Keys are compared by value in the general profile, so a map in descending or
  random order costs more than one in ascending order. The structural
  profile leaves the verdict to a later step and has the same cost for a valid
  item.
- A compound key with a negative zero or a NaN with its sign set is built a
  second time for the comparison, in which zeros and NaNs have no sign.
- The hash is fixed, so that every target does the same work. Keys can be chosen
  to collide. They cost the time of the tree and not that of the table.
- The branches of the tree are not balanced. Their number on a path is bounded
  by the bits of the key and not by the logarithm of the number of keys, in
  return for an insertion that compares each key in full only once.
- The crate has no unsafe code and no vector kernels.
