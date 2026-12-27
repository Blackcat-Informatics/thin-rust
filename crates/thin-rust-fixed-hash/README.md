<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-fixed-hash

A fast hasher with fixed keys, for maps and sets in memory whose behavior must
not depend on a random seed. The standard maps and sets take it as their state.
It gives the same value for the same calls of `Hasher` methods in every run and on
every target.

Its only dependency is `thin-rust-mix`, for one constant. The default feature
`std` finds the AES instructions of the processor at run time. Without it the
crate needs `core` only. It builds for `wasm32-unknown-unknown`, where the standard
library has no source of random seeds. It does not build for x86-64 targets without
hardware floating point, such as `x86_64-unknown-none`, because the compiler refuses
the vector types of the kernel there.

```toml
[dependencies]
thin-rust-fixed-hash = "0.1"
```

## No protection against chosen keys

The keys of the hasher are constants of the source. Someone who chooses the keys
of a map can choose them to collide, and each lookup then walks through all of
them. Use a hasher with a random seed, such as the default of the standard
library, for a map that an opponent can fill:

- the fields, headers or cookies of a request;
- the names in an uploaded file or a document from outside;
- the addresses or identifiers that a network peer sends;
- a cache that many users share and whose keys they choose.

This is not a cryptographic hash. Use `thin-rust-sha2` for the identity of data
and against tampering.

## Use

```rust
use std::collections::{HashMap, HashSet};
use thin_rust_fixed_hash::{FixedHasher, FixedState, hash_one};

let mut ages: HashMap<&str, u32, FixedState> = HashMap::default();
ages.insert("Ada", 36);
assert_eq!(ages["Ada"], 36);

let seen: HashSet<u64, FixedState> = [3, 1, 3].into_iter().collect();
assert_eq!(seen.len(), 2);

// The hash that these maps use, for a table with an index of its own.
assert_eq!(hash_one(&1_u64), 0x0317_b726_10c3_9957);

// One slice that is the whole key, with a tag for its kind.
let name = b"http://example.org/subject";
assert_ne!(
    FixedHasher::hash_terminal(0, name),
    FixedHasher::hash_terminal(1, name),
);
```

`FixedHasher::try_write` and `FixedHasher::try_hash_terminal` ask the caller
before each block of a long key, so a limit on work or a cancellation takes
effect inside one key. `pack_short_bytes` turns a short field into an integer, so
that a key of several short fields costs one write.

## Where the value is the same

Every target and every build of one release gives the same values, with the AES
instructions and without them. The same calls of `Hasher` methods with the same
values give the same result, on 32-bit and on big-endian targets too. A `usize`
counts as a `u64` and an `isize` as an `i64`.

- **Across releases** the function may change. Values are a property of one
  release and must not be stored. No format, message or identity may depend on
  one. For a fixed function take `thin-rust-xxh64` or `thin-rust-fnv`.
- **Across versions of the standard library** the calls that a type makes in its
  `Hash` implementation may change. A slice of integers wider than a byte passes
  its bytes in the order and the width of the target.
- **The order of iteration** of a standard map also depends on its capacity, its
  history and the version of the standard library. It repeats in two runs of one
  program that make the same calls. Sort where the order itself matters.

## How evenly it spreads

`tests/distribution.rs` takes counters, counters with zeros in their low bits,
triples of small numbers, every text of one to three letters, 32,768 names with
a common prefix or suffix, and keys with two or three bits set. For each of these
sets:

- no two keys have the same 64-bit hash;
- the χ² statistic of the low 10 bits and that of the top 7 bits lie below that
  of a random function plus 5 standard deviations.

For an integer and for slices of 3 to 40 bytes, flipping any one bit of 2,048
random inputs flips each bit of the hash for 44% to 56% of them.

## Which inputs take which steps

The value is built from the encryption round of AES (FIPS 197) with fixed keys, and
from the folded multiply. The AES round and the kernel are written here from the
specification of the value and FIPS 197. This is no encryption and no
cryptographic hash.

- An integer takes one AES round, a slice of up to 16 bytes one, a slice of up to 32
  bytes two, and the end of a key two more. A longer slice runs through four lanes,
  with four rounds for every 64 bytes.
- A whole key of 0 to 16 bytes that goes through `hash_terminal` takes no AES round:
  the folded multiply alone computes it. A whole key of over 32 bytes ends in one
  fold after the AES lanes.

On x86-64 and little-endian 64-bit Arm the crate uses the AES instructions of the
processor. Elsewhere, WebAssembly included, it uses tables.

| Build | x86-64 and 64-bit Arm |
| --- | --- |
| The target states the instructions, as with `-C target-cpu=native` | The instructions, without a check |
| Any other target, with `std` | The instructions where the processor has them, found once at run time |
| Any other target, without `std` | The tables |

A map or `hash_one` checks for the instructions once for each key. A caller that
drives a `FixedHasher` itself pays for the check in each call.

## Cost

- No operation allocates, and the state is one block of 16 bytes.
- The tables take 4,096 bytes in the program and are absent where the target states
  the instructions.
- `pack_short_bytes` panics for more than 16 bytes. Nothing else fails or panics.
- All unsafe code stands in one module and calls the AES instructions. The tables
  need none.

In WebAssembly the default hasher of the standard library is faster for texts.
[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
