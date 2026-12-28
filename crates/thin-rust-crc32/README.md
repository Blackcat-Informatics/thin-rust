<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-crc32

CRC-32/ISO-HDLC, the checksum of ISO 3309, gzip, zip and PNG, for one slice
or a message in parts. It links `core` alone, depends on no other crate and
allocates nothing. The crate builds for `wasm32-unknown-unknown`, and without
its default feature for targets that have `core` only.

```toml
[dependencies]
thin-rust-crc32 = "0.1"
```

## Example

```rust
use thin_rust_crc32::{Crc32, Crc32Backend};

// A message at hand.
assert_eq!(Crc32::checksum(b"123456789"), 0xCBF4_3926);

// A message in parts. The result does not depend on the division.
let mut crc = Crc32::new();
crc.update(b"1234");
let prefix = crc.finalize();
crc.update(b"56789");
assert_eq!(prefix, Crc32::checksum(b"1234"));
assert_eq!(crc.finalize(), 0xCBF4_3926);

// Every path that this processor can run gives the same value.
for path in Crc32Backend::all_available() {
    assert_eq!(path.checksum(b"123456789"), Some(0xCBF4_3926));
}
```

## The checksum

| Parameter | Value |
| --- | --- |
| Polynomial | `0x04C11DB7`, bits reflected (`0xEDB88320`) |
| Start of the register | `0xFFFFFFFF` |
| Final XOR | `0xFFFFFFFF` |
| Check value, for `123456789` | `0xCBF43926` |

CRC-32C, the checksum of iSCSI and ext4, has another polynomial and is not
this one. A CRC finds accidental damage. Anyone can make data with a chosen
CRC, so it authenticates nothing.

gzip and zip store the value as four bytes with the low byte first, and PNG
with the high byte first. The crate returns a `u32` and leaves the order to
the caller.

## Items

| Job | Items |
| --- | --- |
| Checksum of one slice | `Crc32::checksum` |
| Checksum of a message in parts | `Crc32::new`, `update`, `finalize`, `reset` |
| Name, compare or force a path | `Crc32Backend` |

No operation can fail. `Crc32Backend::hasher` and `Crc32Backend::checksum`
answer `None` on a path that the processor cannot run.

## The `std` feature

| Form | Dependency line |
| --- | --- |
| Default | `thin-rust-crc32 = "0.1"` |
| `core` only | `thin-rust-crc32 = { version = "0.1", default-features = false }` |

With the feature, the crate asks the processor which instructions it has.
Without it, the crate uses those that the build target enables. The feature
adds no item and changes no result. The crate reads no environment variable.

## Cost

- No operation allocates. A `Crc32` holds a register and its path, and
  buffers no input.
- The work is one pass over the bytes on the first path the processor has:
  carry-less multiplication on 512-bit and then on 128-bit vectors on x86-64,
  the `crc32` instructions on 64-bit Arm, or portable code. On x86-64,
  inputs shorter than 16 bytes go directly to the tables.
- The portable path uses 16 KiB of tables, computed when the crate is
  compiled. WebAssembly has no instruction for this work and runs this path.
- `Crc32Backend` can gain paths, so a `match` on it needs a wildcard arm.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## Joining checksums

Use `Crc32::combine(left, right, right_len)` for consecutive parts in
that order. Supply finalized checksums and the byte length of the right
part as a `u64`. A checksum for an empty part is zero.

When many parts have the same length, prepare a `Crc32Combiner` once.
Each combiner keeps 512 bytes of tables inline and needs no allocation.
Use the actual length for a shorter final part.

```rust
use thin_rust_crc32::{Crc32, Crc32Combiner};

let join = Crc32Combiner::new(3);
let checksum = b"123456789".as_chunks::<3>().0.iter().fold(0, |left, part| {
    join.combine(left, Crc32::checksum(part))
});
assert_eq!(checksum, 0xcbf4_3926);
```

## Unsafe code

One private module, `src/kernel.rs`, contains the processor instructions and
the only unsafe code: two calls into functions that are compiled for a
processor feature. Each has its proof beside it. The portable path is built on
every target, and the tests compare each other path with it. A build for
WebAssembly, or for any target other than x86-64 and little-endian 64-bit Arm,
contains no unsafe code.
