<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-glob`

## Resources

Compiled patterns and pattern sets, a work allowance on every decision, and a
caller-driven file-system walk.

## Automatic

- A compiled pattern matches without allocating. Its tokens and ranges are
  admitted once, at compilation.
- A set shares the leading literal run of adjacent patterns. A cached prefix
  costs one work unit before reuse, so a shared prefix lowers the total work
  without changing which patterns match.

## Opt-in

- Compile a pattern once and reuse it for every candidate. Compilation is the
  only allocating step for a single pattern.
- Compile related patterns as one `CompiledGlobSet` and call `match_literal`
  once per candidate. The set returns every matching index in one pass.
- Use `Mode::Path` for file names. It stops ordinary wildcards at a slash, so a
  match cannot silently cross a directory boundary.
- Give `match_literal` the work allowance your caller can afford. A refusal
  reports the exact consumed work and offset, so a caller can bound its input.

## Maximum throughput

- Group patterns that share a prefix into one set, so the shared prefix is
  checked once for all of them.
- Reuse one workspace slice for `match_literal`. The set writes its indices into
  that slice and allocates nothing per call.

### Caller comparison

The donor is the glob crate of PurRDF at revision `ab0828a`, which its CLI calls
through `CompiledGlob::compile`, `match_literal` and `CompiledGlobSet`. The
comparison runs the same calls on both implementations with the same inputs: 12
path-mode patterns, one set of all of them, and 2000 generated paths of one to
five segments. The workload is not the PurRDF CLI itself.

- Matches, set indices and work totals agree exactly, for 24000 single decisions
  and 2000 set decisions.
- Every decision rerun with an allowance one unit short refuses identically, with
  the same consumed work, pattern and offset, in all 24000 cases.
- The matching loops allocate nothing. The 2001 allocations and 22376 requested
  bytes counted for both come from the harness's own per-decision index copies.
- Median time per pass over the corpus, 7 samples: donor 2.50 ms and 2.80 ms,
  thin-rust-glob 2.48 ms and 2.42 ms on two separate runs. The spread is larger
  than the difference, so the two are not distinguished by speed.

Recorded on AMD Ryzen AI Max+ 395, 98 GB memory, rustc 1.103.0-nightly
(47a8f579a, 2026-12-20), Cargo 1.103.0-nightly, native release build, one
worker thread.

In WebAssembly both implementations give the same matches, indices and work for the
same corpus of 24,810 path bytes. The values are the median time per pass in
milliseconds, with the least and the greatest of 25 batches in brackets, for two runs.

| Calls per pass | Donor | thin-rust-glob |
| --- | --- | --- |
| 24,000 single decisions, first run | 1.64 (1.51–2.30) | 1.51 (1.44–2.21) |
| 24,000 single decisions, second run | 2.04 (1.56–6.47) | 1.88 (1.47–5.57) |
| 2,000 set decisions, first run | 2.06 (1.60–5.34) | 2.09 (1.53–4.19) |
| 2,000 set decisions, second run | 2.02 (1.58–4.15) | 1.87 (1.50–2.91) |

The spread is larger than the difference, so speed does not distinguish the two there
either. The host was busy with other work. The figures are for
`wasm32-unknown-unknown` in the Node.js that reports `v27.0.0-alpha.0.5.0`, with the
flags `--single-threaded --no-liftoff --no-wasm-tier-up --no-wasm-dynamic-tiering`.
They leave out the hash that the native figures include, so do not compare the two.

Not measured: compile time, artifact and package bytes, and the resolved dependency
graph of a minimal caller.

## Minimum memory

| Operation | Measured allocations |
| --- | --- |
| `CompiledGlob::compile`, invalid syntax | 0 (validation precedes any allocation) |
| `CompiledGlob::compile`, valid pattern under a fresh account | 2 allocations, with the admitted byte count |
| `CompiledGlobSet::compile` for 1, 8 and 64 copies of one pattern | recorded per count; the storage is admitted before construction |
| `CompiledGlob::match_literal` | 0 |
| `CompiledGlobSet::match_literal` for 1, 8 and 64 patterns | 0 |
| `CompiledGlobSet::expand_files`, empty root | 1 allocation, 16 bytes requested, 0 retained |
| `CompiledGlobSet::expand_files`, 1 file | 6 allocations, 472 bytes requested, 200 retained |
| `CompiledGlobSet::expand_files`, 16 files | 30 allocations, 3,536 bytes requested, 1,024 retained |
| `CompiledGlobSet::expand_files`, 256 files | 286 allocations, 63,056 bytes requested, 16,384 retained |

The expansion figures are for one directory of nine-byte names and a set of two
patterns that both match every file. The account sees a peak of 2,384 bytes for 16
files and 37,904 bytes for 256. A result allocates about once for each file, for its
path. Dropping the result returns every byte.

- Compile under `Ceiling` or another admission account when the pattern source
  is untrusted. A limit refuses an oversized compilation before its arrays are
  built.
- A set's workspace is a slice the caller owns. Its size is the number of
  patterns; no matching state grows with the input.

## Trade-offs

- Sharing a literal prefix lowers work but changes the reported work figure, so
  compare work totals only between runs of the same set.
- A set with many overlapping patterns can cost more than the sum of its
  individual decisions when the shared prefix does not match. The work law counts
  every source occurrence.
- Matching is not linear-time. A checkpointed greedy search can rescan suffixes,
  and the work allowance is the bound a caller relies on.
