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

The measurements below use the crate's benchmark at
`benches/thin-rust-par-baseline.rs` and the calling code of PurRDF. The host had
32 hardware threads, an AMD Ryzen AI Max+ 395, Linux 7.3.8, and the load was
about 50 during the runs, so the spreads are wide. The crate measurements are
the median of 101 rounds, with the 10th and 90th percentiles in brackets, in
microseconds. The PurRDF measurements are the median of nanoseconds per
iteration over the samples of the donor's own benchmark (quick mode, ten
samples per round), over three rounds, with the least and the greatest of the
rounds in brackets. The code under test is the uncommitted crate source on
`cec61e2`, with eight threads. Read the spreads before any single ratio:
several rows overlap.

### Crate benchmark, native

| Work | In order | Scoped | Standing |
| --- | ---: | ---: | ---: |
| `map`, 256 items of 10 steps | 3.5 (2–4) | 94.6 (63–141) | 18.6 (12–35) |
| `map`, 256 items of 200 steps | 87.4 (83–98) | 167.3 (141–232) | 37.9 (27–67) |
| `map`, 256 items of 3,200 steps | 1,425 (1,384–1,571) | 385 (332–562) | 310 (249–502) |
| `map`, 256 items of 12,800 steps | 5,605 (5,468–6,008) | 999 (926–1,099) | 911 (737–1,646) |
| `join`, two of 1,000 steps | 3.4 (3–3) | 40.4 (25–94) | 5.0 (3–11) |
| `join`, two of 100,000 steps | 344 (332–388) | 249 (202–302) | 202 (184–320) |
| `sort_unstable_by`, 4,096 texts | 236 (180–330) | 215 (152–308) | 176 (137–252) |
| `sort_unstable_by`, 65,536 texts | 8,119 (7,342–10,203) | 4,177 (3,405–5,277) | 3,110 (2,750–3,779) |

The standing pool beats the in-order loop from about 200 steps per item for
`map`, and for the long `join` and the large sort. It loses for a `join` of
1,000 steps, where the handoff costs more than the work.

### PurRDF callers, native

`seq` is the donor's call on one thread. `scoped` and `standing` are the same
call on the crate's pools of eight threads. Values are microseconds per
iteration, the median with the least and the greatest in brackets.

| Donor call | Size | `seq` | `scoped` | `standing` | Standing against `seq` |
| --- | ---: | ---: | ---: | ---: | ---: |
| SHACL focus core, 100,000 nodes | 100k | 300,700 (295,000–305,100) | 72,220 (51,050–128,600) | 74,730 (66,810–88,850) | 4.0× faster |
| SHACL focus core, 1,000,000 nodes | 1M | 2,814,000 (2,609,000–2,842,000) | 735,800 (656,800–1,183,000) | 840,000 (789,600–902,300) | 3.4× faster |
| SHACL closed shapes | 65,536 | 308,600 (274,000–317,300) | 53,470 (53,290–121,500) | 63,750 (51,820–74,730) | 4.8× faster |
| SHACL SPARQL shapes | 4,096 | 177,600 (155,000–182,100) | 34,470 (29,400–68,780) | 30,250 (21,530–33,580) | 5.9× faster |
| SPARQL, scan with filter | — | 161,300 (124,600–199,100) | 40,500 (31,790–42,990) | 39,890 (25,580–48,270) | 4.0× faster |
| SPARQL, arithmetic filter | — | 184,300 (177,500–191,300) | 34,860 (25,800–38,870) | 35,840 (35,100–43,410) | 5.1× faster |
| SPARQL, guarded recursion | — | 760,600 (759,200–765,400) | 168,000 (154,800–190,700) | 172,300 (160,600–204,200) | 4.4× faster |
| BLAKE3, 4 MiB | 4 MiB | 644,200 (494,200–674,300) | 567,300 (215,700–2,068,000) | 282,900 (153,100–394,500) | 2.3× faster |
| BLAKE3, 256 KiB | 256 KiB | 31,400 (30,700–37,100) | 423,700 (375,900–2,269,000) | 31,600 (19,300–40,400) | no difference |
| SHACL canonical sort, 4,000 violations | 4k | 48,460 (41,610–55,790) | 44,230 (39,430–46,580) | 43,690 (39,310–47,570) | no clear difference |
| Seminaive, recursion of 16 | 16 | 253 (236–257) | 907 (725–1,277) | 494 (409–976) | 2.0× slower |
| Seminaive, recursion of 96 | 96 | 10,040 (9,671–10,350) | 14,070 (12,030–20,850) | 26,300 (21,880–37,110) | 2.6× slower |
| SPARQL, group ordering of 10 windows with 3,750 rows | — | 2,955 (1,861–3,373) | 2,321 (1,924–4,440) | 3,710 (2,974–3,881) | 1.3× slower |

The canonical-sort row is the donor's `shacl_canonical_sort` benchmark. Its
standing and scoped medians are within the spread of the in-order loop, so it
shows no measurable gain.

The losses are as real as the gains. The standing pool is slower than the
donor's loop for seminaive recursion and for the grouped ordering of small
windows. The scoped pool is about 13 times slower on the 256 KiB BLAKE3 split,
where the standing pool shows no difference. The seminaive loss is the largest
of these and the crate's own benchmark does not explain it, so a caller should
measure before it moves a recursion onto a pool. Most other rows sit within
the spread.

### WebAssembly

On `wasm32-unknown-unknown` in Node.js v27.0.0-alpha, run with
`--single-threaded --no-liftoff --no-wasm-tier-up --no-wasm-dynamic-tiering`,
the crate runs every operation in order. Each row compares a plain loop with
the crate's call on the same input; the results were checked equal before
timing. Values are microseconds per iteration, the median with the least and
the greatest of 25 batches in brackets. The ratio is the plain loop's median
over the crate's median, so above 1 the crate is faster.

| Operation | Plain loop | `thin-rust-par`, run 1 | Ratio, run 1 | Ratio, run 2 |
| --- | ---: | ---: | ---: | ---: |
| `map`, 256 items of 10 steps | 3.1 (1.9–13.4) | 3.3 (2.1–20.9) | 0.94 | 0.91 |
| `map`, 256 items of 200 steps | 90.4 (81.1–165.6) | 86.0 (80.9–154.9) | 1.05 | 0.98 |
| `map`, 256 items of 3,200 steps | 1,441 (1,372–2,068) | 1,422 (1,377–1,867) | 1.01 | 1.01 |
| `join`, two of 1,000 steps | 3.5 (3.3–5.9) | 3.5 (3.4–4.5) | 1.00 | 1.06 |
| `join`, two of 100,000 steps | 345 (338–563) | 347 (336–675) | 1.00 | 1.04 |
| `sort_unstable_by`, 4,096 texts | 1,023 (786–1,876) | 1,128 (771–1,502) | 0.91 | 0.85 |
| `sort_unstable_by`, 65,536 texts | 35,838 (24,376–314,177) | 42,894 (25,777–121,228) | 0.84 | 0.90 |

The `map` and `join` rows are within the spread. The sort is the observed
loss: the crate's sort is 10 to 18 percent slower than the plain loop at 4,096
texts and 11 to 20 percent slower at 65,536 texts, over the two runs. This
measurement does not establish the cause. Use the standard library's sort in
WebAssembly where the sort is the cost.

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
