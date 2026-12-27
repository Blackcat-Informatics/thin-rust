<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-ed25519`

The cost of an operation is that of its multiplications in the field modulo
`2^255 − 19`, and SHA-512 of the message. See the [README](README.md) for the
items.

## Automatic

- A target with 64-bit pointers holds a field element in four words of 64 bits.
  Every other target, WebAssembly included, holds it in ten limbs of 26 and 25
  bits, whose products fit in 64 bits.
- Key expansion and signing take the multiple of the base point from a table
  that is computed at compile time: 64 additions and four doublings.
- Verification computes `S·B − k·A` in one pass, with one doubling for both
  scalars. It holds 64 odd multiples of `B` in a constant table and makes eight
  odd multiples of `A` on the stack.
- Verification decodes `R` only to name the reason of a refusal. A signature
  that holds costs one inversion and no square root for it.
- `x25519` takes the table of the base point for the coordinate 9.
- With the feature `std`, `thin-rust-sha2` looks for processor instructions for
  SHA-512.

## Opt-in

- Read a key once with `VerifyingKey::from_bytes` and check each signature under
  it with `verify_strict`. `verify_encoded_strict` reads the key on each call,
  which adds about a tenth.
- Keep one `SigningKey`. Each `from_bytes` costs nearly as much as a signature.
- Sign and verify on several threads by sharing the keys, which are `Sync`.
- Build for the processor at hand with `-C target-cpu=native` where the program
  stays on it. This takes a fifth to a quarter of the instructions away.

## Maximum throughput

The figures belong to the program described here and carry over to no other
program without a measurement. It is one loop for each operation, on a message
of 64 bytes. Input and result go through `black_box`. The build uses
`opt-level = 3` and one code generation unit, without link-time optimization, and
`-C target-cpu=x86-64` or `-C target-cpu=native`.

`perf stat -e instructions:u,cycles:u` counted runs of 4,000 operations. The
cycles are the lowest of several runs. The machine carried a load average of 30
to 70, and other runs of the same program took up to 30% more cycles. The counts
of instructions repeat within 0.1%.

| Operation | `x86-64` instructions | `x86-64` cycles | `native` instructions | `native` cycles |
| --- | --- | --- | --- | --- |
| `SigningKey::from_bytes` | 157,995 | 34,056 | 117,980 | 37,569 |
| `SigningKey::sign` | 164,711 | 35,501 | 124,554 | 39,272 |
| `VerifyingKey::from_bytes` | 41,964 | 11,690 | 32,486 | 12,232 |
| `VerifyingKey::verify_strict` | 484,968 | 108,853 | 388,473 | 112,583 |
| `x25519` | 474,202 | 106,121 | 370,188 | 113,443 |
| `x25519` for the coordinate 9 | 155,057 | 33,582 | 115,091 | 33,820 |

The two builds ran one after the other under a changing load, so their cycles do
not compare.

For WebAssembly the program is `wasm32-unknown-unknown`, run by the Node.js that
reports `v27.0.0-alpha.0.5.0` with `--single-threaded --no-liftoff
--no-wasm-tier-up --no-wasm-dynamic-tiering`. The figures are the difference
between runs of 4,000 and 2,000 operations, and the median of five by cycles.

| Operation | Instructions | Cycles |
| --- | --- | --- |
| `SigningKey::from_bytes` | 430,000 | 75,700 |
| `SigningKey::sign` | 449,000 | 80,200 |
| `VerifyingKey::from_bytes` | 88,400 | 26,900 |
| `VerifyingKey::verify_strict` | 1,091,000 | 247,000 |
| `x25519` | 1,066,000 | 210,000 |
| `x25519` for the coordinate 9 | 423,000 | 85,700 |

The choices below come from the same native program. Only variants of this crate
were compared, and no other implementation.

- Four words against five limbs of 51 bits: a mixed addition took 28% fewer
  cycles on `native` and 17% fewer on `x86-64`, and a doubling 12% and 11%.
- Digits of 5 bits for `A`: 404,955 instructions of a verification on `native`,
  against 410,393 with 4 bits and 408,151 with 6.
- Point operations inlined into their callers: a verification on `native` takes
  388,473 instructions in place of 404,955.

The measured source is that of revision
`816d08c191efef6c76dfec6d31bf79c218c4da20`. Its `Cargo.lock` has the SHA-256
`500f9b99f74af5eb703f2aefb6cfdddb326634ec98c1f74cb8f45e512359d3dd` and
names no package from outside this workspace. The builds of the program call
`rustc` directly on the source of each crate, so no lockfile takes part in them.

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory,
Linux 7.3, rustc 1.103.0-nightly (47a8f579a) and Cargo 1.103.0-nightly
(27b02cce6). Each run used one thread. The benchmark of the crate times each
operation.

```sh
make bench CRATE=thin-rust-ed25519
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for each
  of them.
- The two tables take 24 KiB and 6 KiB with four words, and 30 KiB and 7.5 KiB
  with ten limbs. Signing uses the first and verification the second, and the
  linker leaves out a table that no code reaches.
- Verification holds its eight multiples and the digits of both scalars on the
  stack, less than 2 KiB.

## Trade-offs

- Each addition for a secret scalar reads a whole row of the table, 768 bytes
  with four words. A direct access would be faster and would show the digit to
  whoever watches the cache.
- The time of a verification depends on the signature and the key, which are
  public. Do not verify data that is itself a secret.
- A signature is checked alone. There is no batch form, since the equation of a
  batch can accept a signature that this rule refuses.
- The crate has no processor kernel. Vector instructions for products of 52 bits
  are a candidate.
