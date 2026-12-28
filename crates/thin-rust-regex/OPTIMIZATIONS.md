<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-regex`

The cost of a search depends on the way that the compiler finds for a pattern: a
literal, anchored runs, one pass, one word of states, or the ordered machine. See
the [README](README.md) for the syntax and the bounds.

## Resources

Compile once and reuse capture locations. Bound search work across matches and
limit replacement bytes. On refusal the destination retains its original
length.

## Automatic

- The parser resolves groups and nested sets with explicit stacks.
  Alternatives of single literal characters form one set.
  Unicode properties and word boundaries borrow generated intervals. Case
  folding visits the mappings inside each interval. It skips uncased gaps.
  Letter, decimal digit and word tests each use an 8 KiB bitmap for the
  basic multilingual plane. Higher scalars use the same intervals as the
  parser. A set operation that changes the set discards the bitmap.
- Clones share an immutable program. The compiler visits the parsed expression
  on an explicit stack. A split records priority, and a loop returns to one
  split. Full-input runs store counts directly. Other finite counts expand within
  the instruction and set byte limit.
- Literal tests, anchored runs of a set with a unique split and small regular
  programs need no heap scratch for a Boolean. ASCII run membership selects one of
  two 64-bit masks. An unbounded single set can check mixed text directly.
  A short program represents active instructions in one word. Each ASCII
  byte selects a mask of transitions. Unicode scalars test the candidate
  sets that extend beyond ASCII. The compiler closes each successor over
  branches and capture markers once.
- On inputs of at least 128 bytes, an ordered search for a concatenation
  can locate a mandatory literal's first scalar before starting the machine.
  The maximum byte width of the preceding terms bounds how far back the
  earliest start can be. An unbounded prefix still permits rejecting a miss.
- A Boolean search for a leading repeated literal and a literal suffix
  needs only the minimum repetitions immediately before the suffix. The
  ordered search keeps the original bounds to recover the earliest start.
- Short sequences of sets, captures and greedy loops with
  disjoint exits write group offsets in one pass. The leading loop consumes
  consecutive ASCII matches without returning to instruction dispatch.
  All starts inside that greedy run have the same continuation. On failure
  with overlapping candidates the ordered machine resumes at the earliest
  possible start.
- The ordered machine visits each instruction at most once per input
  boundary per pass. The highest priority thread owns its captures. Very
  wide capture matrices use multiple passes over the same immutable input
  to limit simultaneous register storage. Only these programs allocate a
  replay plan with a block width and one byte per block through the last
  saved offset. Only blocks with a save need a pass. If every block is
  empty, one search returns the whole span without copying registers.
  A program beginning with an absolute start assertion launches threads
  only at byte zero and stops when the last path ends. Line anchors can
  still start new paths at later boundaries. A Boolean request can finish
  on the first acceptance. A span request must finish higher priority paths.

## Opt-in

- Use `is_match` for a Boolean and `find` for the whole span. Only request
  `captures` when group boundaries matter. Iterators reuse their work buffers.
  Pass `capture_locations()` to `captures_read` to reuse both scratch and
  offsets across inputs. Replacements reuse the same offset buffer across
  matches.
- Use `replace_literal` for verbatim replacement and `replace_with` to append
  directly to one output string. A miss borrows the original input.
- Use `RegexBuilder::build_with` to derive dialect metadata from the same
  syntax tree. `RegexBuilder::size_limit` bounds the compiled instructions
  and set data. The parser, source, search plan and execution scratch
  have separate storage costs. Parsing charges a separate 32 MiB budget
  for source bytes, nodes and interval lists before program expansion.
- Use `try_is_match` for shared execution budgets. A compact plan charges
  one state and an entry step, then the literal search extent, set
  predicates or candidate bitset transitions. A literal or a minimum witness
  searches only the admitted prefix and charges through the first match.
  An incomplete miss charges the searched prefix through its last complete
  scalar and reports exhaustion. Anchored literals only charge
  the relevant affix. The ordered machine charges entry, visited table
  initialization and each visited instruction. It admits each new path
  before pushing it.
- Use `try_find_iter` or `try_captures_iter` to spend a budget as the walk
  progresses. This admits many short matches without charging the whole
  remaining text at every step. Use `try_captures_read` to reuse the offset
  and search buffers over many inputs. Give `try_replace_all_into` a string
  with enough spare capacity for the result to avoid growing it. The byte
  ceiling applies to the result appended by this call.

## Maximum throughput

Compile once and share the program across workers. Use `is_match` when the
caller needs only a verdict. For repeated group extraction, give each worker
its own `CaptureLocations` and use `captures_read`. Read the offsets before the
next call overwrites them. Use `find_iter` to scan successive spans without
collecting groups.

The table gives the time of one operation in nanoseconds and its ratio to the crate
that this one comes from, at the revision that the inventory names. A ratio above 1.00
is a longer time. Each text has 4,096 bytes with a match at the end, and the patterns
are those of the benchmark.

| Way | Operation | Native, ns | Ratio | WebAssembly, ns | Ratio |
| --- | --- | ---: | ---: | ---: | ---: |
| Literal | `compile` | 193 | 1.04 | 253 | 1.02 |
| Literal | `is_match` | 398 | 1.00 | 612 | 1.02 |
| Literal | `find` | 553 | 1.00 | 639 | 1.00 |
| Literal | `captures_read` | 518 | 1.00 | 778 | 1.00 |
| Literal | `replace_all` | 814 | 0.99 | 674 | 1.00 |
| Literal | `escape` | 4,775 | 1.00 | 14,296 | 0.52 |
| Runs | `compile` | 353 | 0.99 | 427 | 0.96 |
| Runs | `is_match` | 2,279 | 1.00 | 3,189 | 1.00 |
| Runs | `find` | 2,480 | 0.99 | 3,937 | 1.00 |
| Runs | `captures_read` | 2,432 | 1.00 | 3,220 | 1.01 |
| Runs | `replace_all` | 2,687 | 1.00 | 3,522 | 0.99 |
| Runs | `escape` | 4,632 | 1.00 | 7,144 | 0.84 |
| One pass | `compile` | 672 | 0.99 | 958 | 0.97 |
| One pass | `is_match` | 4,858 | 1.00 | 5,190 | 1.06 |
| One pass | `find` | 19,738 | 1.18 | 17,244 | 0.97 |
| One pass | `captures_read` | 18,311 | 1.28 | 17,158 | 0.96 |
| One pass | `replace_all` | 15,271 | 0.92 | 19,565 | 0.93 |
| One pass | `escape` | 5,979 | 1.10 | 15,386 | 0.55 |
| One word | `compile` | 688 | 1.03 | 1,721 | 1.02 |
| One word | `is_match` | 4,439 | 1.00 | 11,008 | 1.07 |
| One word | `find` | 86,725 | 1.00 | 108,832 | 1.00 |
| One word | `captures_read` | 119,666 | 1.00 | 162,895 | 1.02 |
| One word | `replace_all` | 159,236 | 1.00 | 171,160 | 0.99 |
| One word | `escape` | 5,530 | 1.00 | 6,623 | 0.36 |
| Ordered | `compile` | 676 | 1.00 | 1,181 | 1.05 |
| Ordered | `is_match` | 78,013 | 1.00 | 126,841 | 1.00 |
| Ordered | `find` | 86,200 | 1.00 | 155,418 | 1.01 |
| Ordered | `captures_read` | 101,686 | 1.00 | 299,951 | 0.99 |
| Ordered | `replace_all` | 107,806 | 1.00 | 193,314 | 0.96 |
| Ordered | `escape` | 4,421 | 1.00 | 6,612 | 0.30 |

- **Searches** of these texts execute the same number of instructions in both crates,
  to about one part in 100; the ordered searches execute about 1 % fewer here. Their
  times are equal within the spread of the runs. The searches in one pass spread most:
  their ratio lies between 0.73 and 1.42 from run to run. Over 25 processes for each
  crate, the processor cycles of `find`,
  `captures_read` and `find_iter` in one pass have ratios of 1.01, 1.05 and 0.99.
- **Compilation** loses: it executes 2 to 7 % more instructions than the crate of
  origin. In six runs on the native host its time was between 4 % less and 9 % more,
  and for the pattern `\w+` up to 17 % more. The nodes of the syntax tree have the same
  size, and the allocations are equal in number. The difference is in the
  parser and in the construction of the nodes.
- **Placement.** The native figures come from builds that align functions to 64 bytes
  and blocks to 32, for both crates. Without these two flags the place of a short loop
  in the program decides more than the crate does. In two such builds `escape` had
  ratios from 0.80 to 1.27 and `is_match` by runs from 1.12 to 1.24, with equal numbers
  of instructions.
- **WebAssembly** executes `escape` in 0.30 to 0.84 of the time.

Each native figure is the median of three runs, and a run gives the median of 201 pairs
of batches. The WebAssembly figures come from one run of 101 pairs. The two crates
alternate in one process, and every answer is compared first. The ratio is the median
over the pairs. Other programs used the machine, so compare the ratios rather than the
times. Host: AMD Ryzen AI Max+ 395, 32 threads, 93 GiB, Linux 7.3;
`rustc` 1.103.0-nightly (47a8f579a); release profile, `opt-level = 3`, no LTO, one
worker. The WebAssembly build has no extra flags and runs in Node.js 27.0.0-alpha with
`--no-liftoff`; its startup is left out. The native build has these flags:

```text
-C target-cpu=x86-64
-C llvm-args=-align-all-functions=6
-C llvm-args=-align-all-nofallthru-blocks=5
```

`make bench CRATE=thin-rust-regex` measures this crate alone.

## Search under a budget

The table gives median nanoseconds per call ± median absolute deviation
across 25 batches. Each input has 4,096 bytes and one match ending at the
last byte. Each call starts with the default budget. The walks continue to
the end. Capture reads reuse warmed locations, and replacement appends a
hyphen in place of the match into a cleared string with 4,096 bytes of
capacity. Each case checks its answer against the ordinary operation before
timing.

| Operation | Literal | Runs | One pass | One word | Ordered |
| --- | --- | --- | --- | --- | --- |
| `try_find` | 900 ± 62 | 11,504 ± 2,443 | 30,421 ± 1,412 | 83,156 ± 5,639 | 127,686 ± 9,591 |
| `try_find_iter` | 957 ± 99 | 11,115 ± 2,277 | 24,195 ± 6,944 | 88,286 ± 12,659 | 125,350 ± 11,654 |
| `try_captures_read` | 748 ± 69 | 10,885 ± 1,774 | 20,869 ± 5,136 | 147,185 ± 10,090 | 174,428 ± 18,521 |
| `try_captures_iter` | 1,005 ± 49 | 8,758 ± 819 | 28,777 ± 5,271 | 143,764 ± 12,180 | 137,679 ± 6,521 |
| `try_replace_all_into` | 946 ± 119 | 11,952 ± 1,596 | 30,327 ± 2,744 | 92,654 ± 13,819 | 118,178 ± 5,873 |

These are native baselines for version 0.1.1 from the command above on a
shared AMD Ryzen AI Max+ 395 with 93 GiB of memory and Linux 7.3.8.
The run used one worker, the Cargo bench profile, the default
`x86_64-unknown-linux-gnu` target features, no extra flags, Rust
1.103.0-nightly (`47a8f579a`) and Cargo 1.103.0-nightly (`27b02cce6`).
Host load varied between batches. WebAssembly timings for these operations
are unmeasured.

## Minimum memory

Use `find` for a single span. Use noncapturing groups for parentheses that
only set precedence. For occasional group extraction, drop the result of
`captures` after use. Release reusable locations after an unusually large
search if the next batch needs little scratch space.

`tests/allocations.rs` holds these counts, for texts of any length:

| Operation | Literal, runs | One pass | One word | Ordered |
| --- | --- | --- | --- | --- |
| `is_match`, `try_is_match` | 0 | 0 | 0 | 4 |
| `find`, a whole walk of `find_iter`, `split` or `splitn` | 0 | 0 | 4 | 4 |
| `captures` | 0 | 1 | 12 | 12 |
| `captures_read`, `try_captures_read` with used locations | 0 | 0 | 0 | 0 |
| `replace_literal` with a match | 1 | 1 | 5 | 5 |
| `replace_all` with groups | 1 | 2 | 13 | 13 |
| `clone`, and reading a result | 0 | 0 | 0 | 0 |

The two last columns are those of a pattern with two groups. More paths at one time
make a vector grow more often. A replacement longer than what it replaces makes the
output grow. `captures_iter` allocates the groups of each match. A compiled pattern of
the test takes 6 to 24 allocations.

The Unicode tables take part in the program of the caller only as far as it reaches
them. A caller of `Regex::new` reaches all of them.

## Trade-offs

Reusing locations saves allocation work across searches and retains the
capacity of the offset and search buffers between calls. Each concurrent
worker pays that storage cost. For wide ordered captures, the engine
automatically replays the input for each block with saved offsets. Replay
limits the registers held by active paths at the cost of additional passes.
The final result still needs space for all group offsets.

Each match of a walk is a search of its own. A pattern whose preferred
alternative reads to the end before it fails makes a walk quadratic.
