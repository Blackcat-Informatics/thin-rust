<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-multiset

Digests of multisets of 256-bit digests, whatever the order of the members.
A sum follows a set that changes all the time: a member joins or leaves in
constant time, and no member is stored. The sorted preimage gives the identity
of a multiset, which holds against an attack.

The crate depends on `thin-rust-frame` and `thin-rust-error`. It has no feature
and no unsafe code, needs `core` only, allocates nothing and builds for
`wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-multiset = "0.1.2"
thin-rust-frame = "0.1"
```

## Example

```rust
use thin_rust_frame::Domain;
use thin_rust_multiset::{Multiset256, sorted_preimage_with};

// The name of this family of preimages. It belongs to the format.
const ROWS: Domain = Domain::new(b"example/rows/v1");

// In use, a member is the digest of one row.
let mut members = [[0x33; 32], [0x11; 32], [0x33; 32]];

let mut set = Multiset256::default();
set.insert_slice(&members)?;
set.remove([0x11; 32])?;
assert_eq!(set.population(), 2);
assert_eq!(set.sum(), &[0x66; 32]);

// The bytes to hash for the identity. Give them to a digest in place of a Vec.
members.sort_unstable();
let mut preimage = Vec::new();
sorted_preimage_with(ROWS, members, &mut |part| preimage.extend_from_slice(part));
assert_eq!(preimage.len(), 8 + ROWS.len() + 3 * 32 + 16);
# Ok::<(), thin_rust_multiset::MultisetError>(())
```

With a digest, the closure is `|part| digest.update(part)`. The crate chooses
no digest function: the function and the domain belong to the format.

## Choose a value

| | `Multiset256` | `sorted_preimage_with` |
| --- | --- | --- |
| Work for one changed member | Constant | Reads every member again |
| Storage | 48 bytes | The caller's sorted members |
| Different multisets agree by chance | At most 2^-129 | As often as the digest function collides |
| Different multisets agree on purpose | Easy to arrange | Needs a collision of the digest function |
| Use | Drift between two stores, a lost update | An identity, a cache key, a signed value |

The chance for the sum takes the members as independent and uniform, as the
digests of different rows are taken to be. The documentation of the crate gives
the argument for each row.

## The bytes

| Preimage | Bytes |
| --- | --- |
| `accounting_preimage_with` | The framed domain, the population in 16 bytes, the sum in 32 bytes |
| `sorted_preimage_with` | The framed domain, each member in 32 bytes in ascending order, the number of members in 16 bytes |

Every integer has its least significant byte first. The framed domain is its
length in eight bytes and then its bytes, as `thin-rust-frame` writes them. A
member counts in the sum as an integer with its least significant byte first,
and it is sorted as an array of bytes. The bytes are frozen, because stored
values depend on them.

Use a separate domain for each of the two. Under one domain, the sorted
preimage of a single member can be equal to an accounting preimage.

## Checked updates and ordered output

Use `accounting_preimage_len` or `sorted_preimage_len` to check capacity.
Stop after the first sink refusal with `try_accounting_preimage_with` or
`try_sorted_preimage_with`. Discard a partial preimage before retrying.

`insert_slice` and `remove_slice` check the entire change in population
before updating any part of the sum. The error reports the previous count
and the total number of members supplied. An empty slice succeeds.
A repeated member counts once for every occurrence.

`try_sorted_preimage_with` accepts borrowed members. It returns
`SortedError::Descending` with the zero-based index of the first member
smaller than its predecessor. The sink may hold the framed domain and
all preceding members. Equal members remain in the encoding. A count
above `u128::MAX` returns `SortedError::Overflow`.

Use `try_sorted_slice_with` to check order before sending any bytes.
Both functions stop on the first sink error and return it inside
`SortedError::Sink`. Any bytes the sink already accepted stay there.

## Limits

- A removal cannot tell whether the member was there. The caller knows it.
- The population is counted in 128 bits. A change beyond that range is refused
  with a `MultisetError` and leaves the value as it was.
- `sorted_preimage_with` takes the members sorted. A build with debug
  assertions panics where they are not. A build without them writes them in the
  order given.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
