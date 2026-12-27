<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# How to optimize with thin-rust

Decide what the caller needs before measuring: the operation, its inputs,
the limits and the target. Hold them fixed across runs. The
[measurement guide](measurements.md) defines the baseline format and the
conditions to record.

## Choosing an operation

- Prefer the operation that borrows its input and writes to a buffer the
  caller owns. An allocating convenience exists for the common case.
- Take one crate for one job. A crate brings only the thin-rust crates its
  own work requires, so the cost of a capability is visible in the graph.
- Pass explicit limits. A refusal at a limit costs less than work that
  runs out of memory.

## Measuring a change

Measure the complete calling operation as well as the hot loop. Record
elapsed time, allocation calls, requested bytes, peak live bytes and
retained bytes separately. Compare the same workload on a native host and
in WebAssembly before attributing a gain to a specialized kernel.

## Crate guides

Each crate under `crates/` keeps an `OPTIMIZATIONS.md` with five sections:
**Automatic**, **Opt-in**, **Maximum throughput**, **Minimum memory** and
**Trade-offs**. Link each guide once in this table. `make policy` checks
the guides and the table together.

| Package | First choice |
| --- | --- |
| [`thin-rust-alloc-probe`](../crates/thin-rust-alloc-probe/OPTIMIZATIONS.md) | Open a thread window in tests. Use `measure_process` for parallel work and `close_detailed` to separate resizes. |
| [`thin-rust-error`](../crates/thin-rust-error/OPTIMIZATIONS.md) | Stop a visit with `inspect` once the answer is known, and enter a cause only when its code calls for it. Skip the work of computing omitted lists and records. |
| [`thin-rust-args`](../crates/thin-rust-args/OPTIMIZATIONS.md) | Build one `Spec` and pass it to `parse_spec` for every command line. |
| [`thin-rust-hex`](../crates/thin-rust-hex/OPTIMIZATIONS.md) | Render and read in a buffer you own with `encode_to_slice` and `decode_to_slice`. |
| [`thin-rust-blake3`](../crates/thin-rust-blake3/OPTIMIZATIONS.md) | Hash a message that you hold whole with one call of `hash`. |
| [`thin-rust-block`](../crates/thin-rust-block/OPTIMIZATIONS.md) | Give `absorb` the largest parts that you have. Finish a partial block at a runtime width. |
| [`thin-rust-md5`](../crates/thin-rust-md5/OPTIMIZATIONS.md) | Hash a message that you hold whole with one call of `digest`. |
| [`thin-rust-sha1`](../crates/thin-rust-sha1/OPTIMIZATIONS.md) | Hash a message that you hold whole with one call of `digest`. |
| [`thin-rust-sha2`](../crates/thin-rust-sha2/OPTIMIZATIONS.md) | Hash a message that you hold whole with one call of `digest`. |
| [`thin-rust-sha3`](../crates/thin-rust-sha3/OPTIMIZATIONS.md) | Hash a message that you hold whole with one call of `digest`, and read output in the pieces that you use. |
| [`thin-rust-crc32`](../crates/thin-rust-crc32/OPTIMIZATIONS.md) | Pass a message that you hold whole to one call of `Crc32::checksum`. Combine finalized checksums with a 64-bit suffix length. |
| [`thin-rust-deflate`](../crates/thin-rust-deflate/OPTIMIZATIONS.md) | Keep one `GzipDecoder` and one output buffer for many files, with a `reset` before each. |
| [`thin-rust-xxh64`](../crates/thin-rust-xxh64/OPTIMIZATIONS.md) | Hash bytes that you hold whole with one call of `hash`. Finish a borrowed suffix without consuming the prefix. |
| [`thin-rust-fnv`](../crates/thin-rust-fnv/OPTIMIZATIONS.md) | Hash a name that the source knows with `fnv1a64` in a constant. Fold borrowed parts or independent suffixes. |
| [`thin-rust-mix`](../crates/thin-rust-mix/OPTIMIZATIONS.md) | Draw with `splitmix64_next`, index the same stream with `splitmix64_at` or fill a slice with `fill_splitmix64`. |
| [`thin-rust-frame`](../crates/thin-rust-frame/OPTIMIZATIONS.md) | Frame straight into the digest with `frame_le_with`, without a buffer between. |
| [`thin-rust-multiset`](../crates/thin-rust-multiset/OPTIMIZATIONS.md) | Follow a set that changes with `Multiset256`, and read all members for an identity alone. |
| [`thin-rust-ed25519`](../crates/thin-rust-ed25519/OPTIMIZATIONS.md) | Read a key once with `VerifyingKey::from_bytes` and check every signature under it with `verify_strict`. |
| [`thin-rust-testkit`](../crates/thin-rust-testkit/OPTIMIZATIONS.md) | Build the tests with the release profile, and give a costly property its own number of cases. |
