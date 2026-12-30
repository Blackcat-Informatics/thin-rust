<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# General optimizations and crate structure

Start with the smallest useful operation. For a service that reads one field,
that operation ends when it has a borrowed field **and** the required verdict
on the record. For a compressor it ends when the host can reuse the input and
publish the output. Measure up to that boundary. Stopping at the first match
can leave bad input undiscovered. Stopping before a final copy can hide the
most expensive operation.

## Decide who owns each byte

| Lifetime | Useful representation | Cost to check |
| --- | --- | --- |
| Within an input slice | Borrow a slice or record its range | A tiny view can keep a large allocation alive |
| Across transport reads | Carry an unfinished head or character, lend complete fragments to a callback | A fragment expires when its buffer is reused |
| Within an open container | Store a frame, a count and ranges of keys that still matter | Nesting and live keys have different bounds |
| Across calls | Reuse prepared scratch and a destination | Retained capacity follows the largest request |
| Until publication | Stage one bounded item or let the host supply a transaction | A failed direct write can expose a prefix |

[JSON](../crates/thin-rust-json/OPTIMIZATIONS.md) illustrates the distinction
between locating a string in the input and decoding its escapes. A consumer
that forwards the original spelling can take the range. A consumer comparing
decoded names needs the decoded characters. In CBOR even a large definite byte
string can stay borrowed. A map with short keys can cost more scratch because
the reader must detect duplicates. Include both shapes in a benchmark.

## Put policy above the operation

Keep one grammar for validation, skipping, selection and materialization.
Return typed errors with positions before rendering messages. Let a caller
choose a fixed buffer, a reusable allocation or a convenience call. A typed
adapter can turn a borrowed event into a checked field without allocating a
value tree. Build tools can compile a schema ahead of time and leave its parser
out of the application. Check the normal dependency graph of the smallest
caller separately from the graph that builds examples and tests.

A logical limit needs a portable definition. A key can cost a fixed charge
plus its encoded length on every target even when index records have different
sizes on each machine. Report physical storage separately. Include inline
arrays in the object size and account for capacity kept after reset. A fixed
buffer must refuse a request that cannot fit. Verify the exact bound, one
unit less and reuse after a refusal.

## Pay for irregular input when it arrives

* Keep a small number of frames inline where shallow inputs dominate. Measure
  initialization and moves on scalars before increasing that number.
* For ordered keys, compare with the previous key first. Retain enough
  information to distinguish a nonadjacent duplicate from a new key out of
  order. Comparison by value can equate two different encodings. A sort of
  encoded keys alone cannot answer that question.
* When sorting a map, order ranges and inspect the common prefix once. Count
  the bytes moved at final assembly. A large value can dominate that copy
  even when every comparison fits in a register.
* Split independent work only at verified boundaries. A byte offset inside
  a string is not a record boundary. Keep worker count and memory under host
  control and select errors by input position.

## Choose a CPU path with evidence

Look for a run with the same operation in every lane. A fixed-width run of
CBOR integers admits grouped head checks. A single long text field exercises
UTF-8 validation. A byte string exercises neither. Bound a batch by the input,
output and remaining elements. On a failed group check, resume the scalar
operation at the first uncommitted element. Compare offsets and partial
progress as well as final bytes. Repeatedly scanning overlapping groups can
cost more than processing the data once. In CBOR, waiting 32 bytes before
another attempt improves the alternating-width case. Compare a mixed input
with long runs before choosing the retry interval.

Start with safe fixed-size chunks and inspect the optimized caller. Compare
the compiler's vectorization with explicit kernels on supported machines.
[Zstd](../crates/thin-rust-zstd/OPTIMIZATIONS.md) illustrates why independent
scalar operations can keep a CPU busy even where vector instructions exist.
Include feature dispatch, short tails and unaligned inputs in the comparison.
Keep the portable path available and exercise it on WebAssembly. Record the
actual CPU and feature selection for each result.

The [CBOR measurements](../crates/thin-rust-cbor/OPTIMIZATIONS.md) show
two costs that throughput alone misses. Keeping four frames inline removes
heap traffic on shallow records and increases the reader and writer object
sizes. Grouped head checks cut instruction count on homogeneous arrays,
while shuffled keys still pay for the index and sort. Benchmark the actual
distribution before spending more stack space or selecting a CPU target.

## Keep the host in charge of parallel work

Use a [pool](../crates/thin-rust-par/README.md) at the call site when a
batch already has independent ranges. Give each worker its own decoder or
scratch buffer. Collect results in range order and add each range start to
local error offsets. Two malformed records should report the same first
error with one worker or many. If a serial pass must discover boundaries,
time that pass too. Revalidating to find boundaries can consume the gain.

The CBOR pool experiment uses the same number of records at two sizes.
Workers slow the small batch down. Their benefit on the large batch varies
with host load. Keeping the pool outside the wire library also lets a host
schedule decoding alongside decompression within a single memory budget.

## Make a performance claim reproducible

1. Freeze the profile, resource limits, corpus and expected output or first
   error. Include common, reordered and malformed inputs.
2. Compare cold calls with calls after preparation. Reset logical state
   between records. Measure release separately if the host returns memory.
3. Count fresh allocations, resizes, requested bytes, peak live bytes and
   retained capacity with [alloc-probe](../crates/thin-rust-alloc-probe/OPTIMIZATIONS.md).
   State whether the destination was already reserved. A zero net change
   can conceal repeated allocation and release.
4. Time the same complete operation outside the allocation window. Rotate
   alternatives, report the median and spread, and check output on every
   path. Use hardware counters when available to distinguish fewer
   instructions from fewer cache misses.
5. Record the crossover or negative result beside the crate. Follow the
   [measurement convention](measurements.md) and use the
   [optimization index](HOW_TO_OPTIMIZE.md) to find the relevant operation.
