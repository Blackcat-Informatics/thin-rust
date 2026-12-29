<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-par`

Work runs in parallel only when the caller creates a pool and enters it with
`Pool::install`. Outside a pool, every operation runs in order on the calling
thread, so a call that is small or cheap gains nothing from a pool and can
lose by its handoff. The [README](README.md) gives the items and the contract.

## Resources

Create one `Pool` for a process and enter it around each phase, not each call.
Keep work that is short beside the caller's own loop. `chunk_len_for_threads`
gives the chunk length of a plan, and a plan of one chunk runs on the caller.

## Automatic

- **Fixed chunk plans.** A plan's chunk boundaries depend only on the input
  length and the chunk length. Threads claim chunk indexes from one counter and
  write each result to that chunk's own slot, so results come back in order with
  no merge step.
- **Inline single chunks.** A plan of one chunk runs on the calling thread.
- **Nested plans help themselves.** A thread that starts a plan from inside a
  worker takes part in it and waits only for chunks another thread is running.
- **Scoped threads start for each piece of work.** The scoped pool starts a
  thread for a free seat in a plan or a `join`, and one for each other worker
  in a `broadcast`. In a plan or a `join`, a refused thread leaves its work to
  the threads that exist. A `broadcast` returns `PoolError::Spawn` instead, and
  its closure may already have run on some workers.

## Opt-in

- **`Pool::new(n)` with standing threads** keeps `n` workers between calls, so
  repeated plans do not start threads. A thread-local state survives from one
  plan to the next. This form is the one with the unsafe module.
- **`PoolBuilder::scoped()`** keeps no thread between calls and uses only safe
  code. Use it for rare, long work or where the unsafe module is not wanted.
- **`start_handler`** runs once on each standing worker before it takes work.
- **`map_chunks_init` and `map_init`** give each thread one scratch state for
  the whole plan. Use them where each item would otherwise allocate.

## Maximum throughput

Each measurement below is tied to the crate at `c6548ce`. The host had 32
hardware threads, an AMD Ryzen AI Max+ 395, Linux 7.3.8, and its load average
was between 27 and 59 during the runs, because other sessions used the same
machine. The spreads are wide, so read them before any single ratio.

### Crate benchmark, native

`benches/thin-rust-par-baseline.rs` ran twice, at eight threads. Each cell is
the median in microseconds, with the first run before the slash and the second
after it. The benchmark prints the 10th and 90th percentiles of each run, which
this table omits.

| Work | In order | Scoped | Standing |
| --- | ---: | ---: | ---: |
| `map`, 256 items of 10 steps | 3.1 / 2.5 | 318.7 / 108.3 | 27.6 / 13.9 |
| `map`, 256 items of 50 steps | 22.3 / 17.6 | 220.9 / 192.5 | 54.6 / 50.7 |
| `map`, 256 items of 200 steps | 93.0 / 70.0 | 306.4 / 150.8 | 166.8 / 42.3 |
| `map`, 256 items of 800 steps | 429.5 / 267.3 | 442.2 / 303.9 | 426.4 / 133.8 |
| `map`, 256 items of 3,200 steps | 1,451.9 / 1,086.0 | 404.1 / 629.1 | 386.5 / 414.5 |
| `map`, 256 items of 12,800 steps | 5,684.1 / 4,036.1 | 985.5 / 866.0 | 1,023.0 / 759.6 |
| `join`, two of 1,000 steps | 3.3 / 3.0 | 36.1 / 49.5 | 5.5 / 6.3 |
| `join`, two of 10,000 steps | 34.5 / 30.5 | 55.4 / 70.3 | 21.4 / 25.2 |
| `join`, two of 100,000 steps | 341.5 / 290.2 | 235.0 / 203.1 | 194.6 / 188.5 |
| `sort_unstable_by`, 4,096 texts | 276.3 / 225.4 | 210.9 / 182.6 | 199.5 / 164.4 |
| `sort_unstable_by`, 65,536 texts | 10,231.4 / 8,081.1 | 5,393.6 / 4,737.9 | 4,340.0 / 3,011.1 |

Both runs put the standing pool ahead of the in-order loop for maps of 3,200
steps and more, for the 100,000-step `join` and for the large sort. Both runs
put it behind the loop for the 1,000-step `join`, where the handoff costs more
than the work. The 200-step map does not agree across the two runs. A caller
measures its own size before it moves work onto a pool.

### PurRDF callers, native

The PurRDF benchmarks ran each call with one thread (`seq`), with the scoped
pool and with the standing pool, each at eight threads. Each
cell is the median in microseconds over three rounds, with the least and the
greatest of the three rounds in brackets. The ratios are medians: above 1 the
first form is faster.

| Donor call | Size | `seq` | `scoped` | `standing` | Standing against `seq` | Standing against `scoped` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| BLAKE3 split | 64 KiB | 9.8 (9.6–10.8) | 9.3 (6.9–9.5) | 9.6 (9.5–9.7) | no difference | no difference |
| BLAKE3 split | 256 KiB | 38.7 (36.6–44.7) | 486.1 (253.0–487.0) | 21.1 (16.9–35.1) | 1.8× faster | 23× faster |
| BLAKE3 split | 1 MiB | 167.1 (159.0–174.0) | 360.3 (325.7–517.6) | 64.0 (38.1–143.4) | 2.6× faster | 5.6× faster |
| BLAKE3 split | 4 MiB | 659.2 (652.0–865.5) | 570.2 (434.4–917.0) | 156.8 (155.1–411.1) | 4.2× faster | 3.6× faster |
| SHACL focus core | 1,024 | 2,720.0 (2,551.0–3,030.0) | 2,134.0 (1,937.0–2,246.0) | 2,174.0 (2,011.0–2,824.0) | 1.3× faster | no difference |
| SHACL focus core | 100,000 | 332,200 (311,500–379,300) | 75,980 (68,970–96,370) | 70,050 (61,210–114,900) | 4.7× faster | no difference |
| SHACL focus core | 1,000,000 | 3,656,000 (2,943,000–3,697,000) | 791,200 (652,200–871,900) | 738,600 (603,300–854,500) | 5.0× faster | no difference |
| SHACL closed shapes | 65,536 | 286,100 (281,000–289,200) | 59,910 (59,260–68,490) | 56,210 (32,760–83,040) | 5.1× faster | no difference |
| SHACL SPARQL shapes | 4,096 | 147,500 (110,300–171,800) | 27,380 (26,950–38,000) | 26,770 (26,530–46,360) | 5.5× faster | no difference |
| SHACL unique values | 65,536 | 156,800 (150,100–159,100) | 89,990 (80,050–120,000) | 121,500 (86,150–171,200) | 1.3× faster | 0.74× (slower) |
| SHACL canonical sort | 4,000 violations | 58,930 (41,890–62,700) | 50,980 (50,830–66,820) | 56,820 (51,180–79,610) | no difference | no difference |
| SPARQL scan with filter | — | 188,300 (159,300–196,000) | 44,150 (31,650–44,470) | 35,940 (32,930–49,870) | 5.2× faster | no difference |
| SPARQL arithmetic filter | — | 184,700 (180,900–203,800) | 36,270 (27,930–36,330) | 35,100 (27,990–38,640) | 5.3× faster | no difference |
| SPARQL guarded recursion | — | 659,100 (595,800–777,900) | 170,400 (157,500–196,400) | 159,400 (131,700–174,400) | 4.1× faster | no difference |
| SPARQL group aggregate | — | 63,270 (53,710–78,480) | 44,610 (35,180–53,670) | 41,560 (37,540–50,930) | 1.5× faster | no difference |
| SPARQL ordered window, 10 rows at 3,750 | — | 3,358 (2,135–4,528) | 3,782 (2,583–4,353) | 3,415 (3,238–3,595) | no difference | no difference |
| Seminaive recursion | 16 | 238.5 (234.5–280.9) | 1,277.0 (586.2–1,521.0) | 521.0 (338.7–817.9) | 2.2× slower | 2.5× faster |
| Seminaive recursion | 48 | 2,337.0 (2,148.0–2,823.0) | 4,203.0 (2,917.0–8,894.0) | 7,809.0 (2,615.0–7,824.0) | 3.3× slower | 1.9× slower |
| Seminaive recursion | 96 | 9,282.0 (8,847.0–12,320.0) | 15,050.0 (9,549.0–17,310.0) | 22,510.0 (15,170.0–35,100.0) | 2.4× slower | 1.5× slower |
| Seminaive fan-out | 48 | 82,270 (81,930–123,000) | 77,390 (69,190–112,700) | 100,400 (99,760–109,600) | 1.2× slower | 1.3× slower |
| N-Quads parse, parallel | 50,000 lines | 359,000 (290,100–403,700) | 244,400 (197,700–310,500) | 294,500 (267,400–329,000) | 1.2× faster | 1.2× slower |

The BLAKE3 split is the one caller where the standing pool beats the scoped
pool by a margin the spreads separate, at 256 KiB, 1 MiB and 4 MiB. The scoped
pool is slower than the donor's loop at 256 KiB and 1 MiB, because it starts a
thread for each piece of work. Most other rows show no difference between the
two pools. The standing pool is slower than both the loop and the scoped pool
for seminaive recursion at 48 and 96 and for the fan-out at 48. The SHACL
unique-values row is slower on the standing pool, and the spreads overlap.

### WebAssembly

On `wasm32-unknown-unknown`, run once in Node.js v27.0.0-alpha.0 with
`--single-threaded --no-liftoff --no-wasm-tier-up --no-wasm-dynamic-tiering`,
the crate runs every operation in order. Each row compares a plain loop with
the crate's call on the same input, checked equal before timing. Values are
microseconds per iteration, the median with the least and the greatest of 25
batches in brackets. The ratio is the plain loop's median over the crate's
median, so above 1 the crate is faster.

| Operation | Plain loop | `thin-rust-par` | Ratio |
| --- | ---: | ---: | ---: |
| `map`, 256 items of 10 steps | 1.5 (1.5–2.3) | 1.6 (1.5–3.4) | 0.94 |
| `map`, 256 items of 200 steps | 65.6 (60.6–66.8) | 65.3 (61.2–95.6) | 1.00 |
| `map`, 256 items of 3,200 steps | 989.2 (909.3–1,390.3) | 1,020.3 (913.7–1,477.9) | 0.97 |
| `join`, two of 1,000 steps | 2.7 (2.5–7.7) | 2.7 (2.5–3.0) | 1.00 |
| `join`, two of 100,000 steps | 256.1 (235.1–305.9) | 260.3 (234.8–331.5) | 0.98 |
| `sort_unstable_by`, 4,096 texts | 875.5 (598.6–1,151.6) | 923.1 (640.5–1,057.8) | 0.95 |
| `sort_unstable_by`, 65,536 texts | 33,712.3 (22,150.6–45,560.4) | 33,675.8 (24,506.0–44,619.5) | 1.00 |

Every row is within the spread of the plain loop, so the crate's operations
cost the same as the loop in WebAssembly on this run. Earlier runs on an
earlier revision showed the sort 10 to 20 percent slower; this revision does
not reproduce that difference.

## Minimum memory

| Operation | Allocations on the standing pool |
| --- | ---: |
| `for_each_index`, `for_each`, `for_each_until` | 1 |
| `map_chunks`, `map_chunks_init` | 2 |
| `try_map_chunks` | 3 |
| `broadcast` | 2 |
| `map`, `map_init` (eight chunks) | 12 |
| `map_mut` (eight chunks) | 13 |
| `join`, `sort_unstable_by` | 0 |

`tests/allocations.rs` asserts these counts for calls inside a standing pool of
two threads. `Pool::install` from outside the pool allocates once more. The
same test prints the scoped counts without asserting them.

- A plan holds one result slot per chunk. A larger minimum chunk means fewer
  slots. `try_map_chunks` reserves its slots and its result before any chunk
  runs, so a refusal returns before work starts.
- On WebAssembly no threads exist and a plan runs one chunk at a time, so only
  one chunk's state is live.

## Trade-offs

- **Standing threads hold memory and processor time between plans.** The spin
  before parking uses a little more processor time for lower latency on short
  waits.
- **The scoped pool starts a thread for each piece of work.** That is the
  reason the 256 KiB BLAKE3 split is slow on it, so keep the standing pool for
  repeated calls.
- **A broadcast is refused inside a plan** with `PoolError::BroadcastInsidePlan`.
  Call it from outside the pool or from inside `install`.
- **The donor's default pool is gone.** A caller that creates no pool runs
  sequentially. That follows the contract, which gives each caller the choice
  of its pool.
