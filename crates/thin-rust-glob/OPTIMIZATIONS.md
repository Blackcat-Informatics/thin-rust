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
  costs one work unit, so a shared prefix of two or more tokens lowers the total
  work without changing which patterns match.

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
- A pass makes the 24000 single and 2000 set decisions and hashes every result.
  Its time in milliseconds, as the median with the least and the greatest of 25
  batches in brackets, in alternating order: donor 1.98 (1.28–2.65) and thin-rust-glob
  2.05 (1.28–3.03) in the first run, 1.42 (1.17–2.55) and 1.38 (1.16–2.45) in the
  second. The spread is larger than the difference, so speed does not distinguish them.

Recorded on AMD Ryzen AI Max+ 395, 98 GB memory, Linux 7.3.8, target
`x86_64-unknown-linux-gnu` with its default features, rustc and Cargo 1.103.0-nightly
(47a8f579a, 2026-12-20), release profile, one thread. The host was busy with other
work. The harness holds the donor as a dependency, so it is kept outside this
repository. Its source, lockfile and raw batches are not published, so this
comparison cannot be repeated from the repository alone.

`make bench CRATE=thin-rust-glob` measures this crate alone. On the same host, 1,000
paths against 6 patterns took 287 µs (251–684) as single decisions and 172 µs
(165–375) as one set, for the same 64,313 units of work.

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
either. The figures are for
`wasm32-unknown-unknown` in the Node.js that reports `v27.0.0-alpha.0.5.0`, with the
flags `--single-threaded --no-liftoff --no-wasm-tier-up --no-wasm-dynamic-tiering`.
They leave out the hashing of results that the native figures include, so do not compare the two.

### Minimal caller

Each minimal caller calls `compile` and `match_literal` in `Mode::Path` from one exported
function. Its release build uses fat LTO, one code generation unit, `panic = "abort"` and
stripped symbols. The native target is `x86_64-unknown-linux-gnu` and the WebAssembly target
is `wasm32-unknown-unknown`, both on the toolchain recorded above. Artifact bytes are the
built executable or module. The graph counts the normal and build dependencies that
resolve for the target, excluding the caller and including the glob crate.

| Glob crate in the caller | Native bytes | WebAssembly bytes | Native graph | WebAssembly graph |
| --- | --- | --- | --- | --- |
| None | 318,856 | 1,392 | 0 | 0 |
| PurRDF `purrdf-glob`, pinned revision `ab0828a` | 341,208 | 43,707 | 12 | 11 |
| PurRDF `purrdf-glob` 5.1.3, published on crates.io | 341,400 | 43,895 | 12 | 11 |
| `thin-rust-glob` 0.1.0 | 340,472 | 43,737 | 3 | 3 |

The published archive and the pinned donor build to different sizes. Their `purrdf-glob`
source is identical, but the other donor crates differ between the release and the pin,
and this document does not attribute the size difference to any one of them. The
`purrdf-glob` 5.1.3 archive on crates.io is 55,526 bytes; the pinned donor has no archive.
The packaged size of this crate is not recorded here, because the archive contains this
document. Its packaged size is reported for each revision with the release check.

The WebAssembly callers for the pinned donor and for `thin-rust-glob` return the same fold
over 44,088 decisions: 22 patterns against 2,004 paths. Each pair is one decision. A pattern
that does not compile is one refusal for each of its paths, so it adds to the count without
a match. The comparison includes pattern refusals and work refusals. It uses its own
callers, not the size callers above, and the published archive is not part of it.

Not measured: compile time. The build time of a single build on a loaded host is not a
measurement, so this document makes no claim about compile time.

## Minimum memory

| Operation | Measured allocations |
| --- | --- |
| `CompiledGlob::compile`, invalid syntax | 0 (validation precedes any allocation) |
| `CompiledGlob::compile`, valid pattern | 1 for its tokens and 1 for its ranges; an empty array takes none |
| `CompiledGlobSet::compile` for 1, 8 and 64 copies of `**/a[bc]*` | 3 allocations each, of 136, 1,088 and 8,704 bytes |
| `CompiledGlob::match_literal` | 0 |
| `CompiledGlobSet::match_literal` for 1, 8 and 64 patterns | 0 |
| `CompiledGlobSet::expand_files`, empty root | 1 allocation, 16 bytes requested, 0 retained |
| `CompiledGlobSet::expand_files`, 1 file | 6 allocations, 472 bytes requested, 200 retained |
| `CompiledGlobSet::expand_files`, 16 files | 30 allocations, 3,536 bytes requested, 1,024 retained |
| `CompiledGlobSet::expand_files`, 256 files | 286 allocations, 63,056 bytes requested, 16,384 retained |

The expansion figures are for one directory of eight-byte names and a set of two
patterns that both match every file, on a 64-bit target. The account sees a peak of 2,384 bytes for 16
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
- A set never costs more work than its patterns cost one by one. Without a shared
  prefix it costs the same work, and it still returns all indices in one call.
- Matching is not linear-time. A checkpointed greedy search can rescan suffixes,
  and the work allowance is the bound a caller relies on.
