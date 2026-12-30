<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-par`

Work runs in parallel only when the caller creates a pool and enters it with
`Pool::install`, or calls `Pool::broadcast` on one. Outside a pool, every operation runs in order on the calling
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
- **A scoped broadcast takes every worker or none.** If one is in use, the call
  returns `PoolError::BroadcastWorkersBusy` before any callback runs, so no two
  running threads have the same worker index. A worker is free again when its
  own callback ends. Until then, a plan or a join in another callback runs
  without it.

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

Each measurement below is of the crate at `c6548ce`. No timed call uses
`broadcast`. The host had 32
hardware threads, an AMD Ryzen AI Max+ 395, Linux 7.3.8, and its load average
was between 27 and 59 during the runs, because other sessions used the same
machine. The spreads are wide, so read them before any single ratio.

Build: `rustc 1.103.0-nightly (47a8f579a 2026-12-20)`, run with
`cargo bench --locked -p thin-rust-par --bench thin-rust-par-baseline`. The
workspace declares no profile. The `bench` profile takes `opt-level = 3`, thin
LTO, one codegen unit and stripped symbols from the Cargo configuration of the
host (`[profile.release]` in `~/.cargo/config.toml`). Another machine with other
settings builds a different binary from the same command.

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

In both runs the median of the standing pool is below that of the in-order
loop for maps of 800 steps and more, for both sorts and for a `join` of 10,000
steps and more. It is above it for maps of 10 and 50 steps and for the
1,000-step `join`. The two runs disagree on the 200-step map. The percentiles
of the map rows are wide and overlap in places. A caller measures its own size
before it moves work onto a pool.

### PurRDF callers, native

Build: the PurRDF benchmarks at revision `ab0828acfe6772b35b4b2999c49739ce26f8eefe`,
compiled with `rustc 1.103.0-nightly (47a8f579a 2026-12-20)`. Their `bench`
profile takes `opt-level = 3`, fat LTO, one codegen unit and symbols kept.

The measured pool was not PurRDF's own `purrdf-par`. A scratch shim replaced
the crate `crates/par` with an interface over `thin-rust-par`. The shim reads
`PAR_FORM` (`seq`, `scoped` or `standing`) to choose the form, and `PAR_THREADS`
sets the thread count, 8 in these runs. `seq` makes the same calls on one
thread. The shim is not part of the repository, so PurRDF at that revision does
not reproduce these numbers without it. The donor benchmark binaries run with
`--bench --quick`, and the rounds alternate the forms so that each form runs at
each position.

The PurRDF benchmarks ran each call with one thread (`seq`), with the scoped
pool and with the standing pool. Each pool has eight threads. Each cell is the
median in microseconds over three rounds, with the least and the greatest round
in brackets. The last two columns divide the median of `seq` and of `scoped` by
that of `standing`, so above 1 the standing pool is faster. A dagger marks a
ratio where the two ranges do not overlap. The table has every row that ran.

| Benchmark | `seq` | `scoped` | `standing` | `seq` / `standing` | `scoped` / `standing` |
| --- | ---: | ---: | ---: | ---: | ---: |
| `gts_blake3_split/65536` | 9.8 (9.6–10.8) | 9.3 (6.9–9.5) | 9.6 (9.5–9.7) | 1.01 | 0.97 † |
| `gts_blake3_split/262144` | 38.7 (36.6–44.7) | 486.1 (253.0–487.0) | 21.1 (16.9–35.1) | 1.83 † | 23.06 † |
| `gts_blake3_split/1048576` | 167.1 (159.0–174.0) | 360.3 (325.7–517.6) | 64.0 (38.1–143.4) | 2.61 † | 5.63 † |
| `gts_blake3_split/4194304` | 659.2 (652.0–865.5) | 570.2 (434.4–917.0) | 156.8 (155.1–411.1) | 4.20 † | 3.64 † |
| `shacl_focus_core/1024` | 2,720 (2,551–3,030) | 2,134 (1,937–2,246) | 2,174 (2,011–2,824) | 1.25 | 0.98 |
| `shacl_focus_core/2048` | 5,621 (4,956–6,196) | 1,880 (1,805–2,180) | 1,907 (1,891–5,428) | 2.95 | 0.99 |
| `shacl_focus_core/3000` | 7,931 (7,703–10,290) | 2,547 (2,460–2,565) | 2,598 (2,046–5,170) | 3.05 † | 0.98 |
| `shacl_focus_core/100000` | 332,200 (311,500–379,300) | 75,980 (68,970–96,370) | 70,050 (61,210–114,900) | 4.74 † | 1.08 |
| `shacl_focus_core/1000000` | 3,656,000 (2,943,000–3,697,000) | 791,200 (652,200–871,900) | 738,600 (603,300–854,500) | 4.95 † | 1.07 |
| `shacl_focus_closed/512` | 1,651 (1,614–1,856) | 1,367 (1,202–1,704) | 1,430 (950.8–1,575) | 1.15 † | 0.96 |
| `shacl_focus_closed/4096` | 16,150 (15,380–16,640) | 4,367 (3,161–4,543) | 3,995 (2,412–5,830) | 4.04 † | 1.09 |
| `shacl_focus_closed/65536` | 286,100 (281,000–289,200) | 59,910 (59,260–68,490) | 56,210 (32,760–83,040) | 5.09 † | 1.07 |
| `shacl_focus_sparql/64` | 2,630 (2,341–2,920) | 2,444 (2,405–2,718) | 2,399 (1,541–3,494) | 1.10 | 1.02 |
| `shacl_focus_sparql/512` | 18,700 (15,360–21,700) | 20,180 (20,100–22,120) | 20,100 (17,340–25,360) | 0.93 | 1.00 |
| `shacl_focus_sparql/4096` | 147,500 (110,300–171,800) | 27,380 (26,950–38,000) | 26,770 (26,530–46,360) | 5.51 † | 1.02 |
| `shacl_focus_unique_values_for/512` | 556.1 (436.8–630.1) | 577.3 (575.4–682.4) | 659.0 (535.5–694.9) | 0.84 | 0.88 |
| `shacl_focus_unique_values_for/4096` | 6,500 (5,135–6,773) | 5,407 (5,394–8,958) | 6,324 (6,275–10,020) | 1.03 | 0.85 |
| `shacl_focus_unique_values_for/65536` | 156,800 (150,100–159,100) | 89,990 (80,050–120,000) | 121,500 (86,150–171,200) | 1.29 | 0.74 |
| `shacl_canonical_sort/violations_4000_unsorted_focus` | 58,930 (41,890–62,700) | 50,980 (50,830–66,820) | 56,820 (51,180–79,610) | 1.04 | 0.90 |
| `query_eval/a_selective_join` | 1,057 (844.4–1,334) | 1,161 (981.9–1,170) | 1,168 (1,158–1,360) | 0.90 | 0.99 |
| `query_eval/b_scan_filter` | 188,300 (159,300–196,000) | 44,150 (31,650–44,470) | 35,940 (32,930–49,870) | 5.24 † | 1.23 |
| `query_eval/c_optional_heavy` | 197,300 (122,500–227,400) | 86,950 (81,170–109,600) | 110,100 (83,380–135,000) | 1.79 | 0.79 |
| `query_eval/d_union_4` | 45,510 (37,060–55,670) | 46,860 (39,090–53,500) | 51,440 (44,750–56,100) | 0.88 | 0.91 |
| `query_eval/e_group_aggregate` | 63,270 (53,710–78,480) | 44,610 (35,180–53,670) | 41,560 (37,540–50,930) | 1.52 † | 1.07 |
| `query_eval/f_path_transitive` | 76,900 (51,880–88,230) | 62,610 (57,150–71,400) | 63,150 (60,920–79,360) | 1.22 | 0.99 |
| `query_eval/g_order_by_limit` | 3,719 (1,898–11,170) | 4,854 (3,757–6,514) | 3,413 (2,923–4,112) | 1.09 | 1.42 |
| `query_eval/h_distinct_dept` | 2,462 (1,894–3,627) | 2,147 (1,886–3,045) | 2,344 (2,246–2,773) | 1.05 | 0.92 |
| `query_eval/i_construct_blank_free` | 93,360 (86,780–147,800) | 84,120 (83,780–87,300) | 106,200 (88,600–113,300) | 0.88 | 0.79 † |
| `query_eval/j_construct_blank_bearing` | 137,500 (114,500–206,200) | 123,100 (111,700–141,100) | 121,300 (106,700–166,500) | 1.13 | 1.01 |
| `query_eval/l_single_group_aggregate` | 30,780 (28,880–33,270) | 17,850 (15,770–20,360) | 19,570 (16,170–32,290) | 1.57 | 0.91 |
| `query_eval/m_arithmetic_dense_filter` | 184,700 (180,900–203,800) | 36,270 (27,930–36,330) | 35,100 (27,990–38,640) | 5.26 † | 1.03 |
| `query_eval/n_optional_filter` | 24,620 (22,360–25,430) | 22,050 (19,480–25,740) | 22,810 (19,590–29,490) | 1.08 | 0.97 |
| `query_eval/o_minus_disjoint` | 13,230 (12,590–13,990) | 14,290 (12,470–16,090) | 12,830 (12,810–15,390) | 1.03 | 1.11 |
| `query_eval/p_langmatches_filter` | 21,470 (18,790–23,010) | 11,810 (10,620–14,780) | 12,430 (10,610–20,060) | 1.73 | 0.95 |
| `query_eval/q_construct_blank_coref` | 253,500 (238,300–287,700) | 272,000 (212,200–293,400) | 242,000 (204,700–289,600) | 1.05 | 1.12 |
| `query_eval/r_path_reverse_star` | 59,380 (56,390–62,740) | 66,240 (57,420–76,190) | 61,980 (50,860–66,980) | 0.96 | 1.07 |
| `query_eval/s_guarded_recursion` | 659,100 (595,800–777,900) | 170,400 (157,500–196,400) | 159,400 (131,700–174,400) | 4.13 † | 1.07 |
| `query_eval/k_property_function_join` | 70,750 (51,690–80,080) | 84,320 (75,360–89,130) | 64,770 (59,080–73,970) | 1.09 | 1.30 † |
| `query_eval/g_order_window_1_0` | 2,125 (1,619–8,290) | 2,989 (2,710–6,620) | 2,274 (1,855–6,724) | 0.93 | 1.31 |
| `query_eval/g_order_window_100_20` | 2,638 (2,392–5,108) | 3,559 (2,397–4,255) | 3,295 (1,833–3,640) | 0.80 | 1.08 |
| `query_eval/g_order_window_10_3750` | 3,358 (2,135–4,528) | 3,782 (2,583–4,353) | 3,415 (3,238–3,595) | 0.98 | 1.11 |
| `query_eval/g_order_window_10_26250` | 2,390 (1,362–3,094) | 2,520 (2,005–2,983) | 2,258 (1,862–2,450) | 1.06 | 1.12 |
| `query_eval/g_order_window_10_29968` | 2,052 (1,759–4,186) | 1,998 (1,813–2,677) | 1,924 (1,897–2,257) | 1.07 | 1.04 |
| `query_eval/g_order_window_3750_0` | 4,564 (4,401–5,414) | 5,397 (4,004–6,365) | 5,234 (3,677–5,626) | 0.87 | 1.03 |
| `query_eval/g_order_window_15000_0` | 9,612 (8,225–11,840) | 9,909 (7,947–12,650) | 9,487 (6,717–10,430) | 1.01 | 1.04 |
| `query_eval/g_order_window_30000_0` | 15,370 (14,390–20,320) | 17,510 (13,940–19,670) | 17,260 (14,230–18,270) | 0.89 | 1.01 |
| `query_eval/g_order_window_computed_key` | 3,216 (2,638–11,250) | 4,947 (2,910–5,611) | 2,446 (2,421–3,564) | 1.31 | 2.02 |
| `query_eval/g_order_window_triple_key` | 112,700 (109,600–219,000) | 109,000 (99,680–149,900) | 125,800 (118,400–136,500) | 0.90 | 0.87 |
| `seminaive_fanout/8` | 402.6 (332.4–442.0) | 432.0 (292.9–456.3) | 411.9 (368.8–456.6) | 0.98 | 1.05 |
| `seminaive_fanout/24` | 12,100 (9,185–14,120) | 10,840 (7,632–14,350) | 12,430 (12,370–12,760) | 0.97 | 0.87 |
| `seminaive_fanout/48` | 82,270 (81,930–123,000) | 77,390 (69,190–112,700) | 100,400 (99,760–109,600) | 0.82 | 0.77 |
| `seminaive_frame_width/2` | 12.3 (11.2–13.7) | 10.4 (9.2–10.8) | 12.9 (11.6–13.1) | 0.95 | 0.81 † |
| `seminaive_frame_width/6` | 25.1 (23.8–27.7) | 22.4 (19.6–23.2) | 29.9 (24.9–30.0) | 0.84 | 0.75 † |
| `seminaive_frame_width/12` | 61.5 (52.6–63.6) | 40.1 (35.1–50.5) | 69.2 (42.6–75.1) | 0.89 | 0.58 |
| `seminaive_recursion/16` | 238.5 (234.5–280.9) | 1,277 (586.2–1,521) | 521.0 (338.7–817.9) | 0.46 † | 2.45 |
| `seminaive_recursion/48` | 2,337 (2,148–2,823) | 4,203 (2,917–8,894) | 7,809 (2,615–7,824) | 0.30 | 0.54 |
| `seminaive_recursion/96` | 9,282 (8,847–12,320) | 15,050 (9,549–17,310) | 22,510 (15,170–35,100) | 0.41 † | 0.67 |
| `native_codecs_parse_50k/nquads_50k_sequential` | 333,300 (329,300–408,100) | 330,600 (205,200–402,400) | 414,300 (246,800–475,500) | 0.80 | 0.80 |
| `native_codecs_parse_50k/nquads_50k_parallel` | 359,000 (290,100–403,700) | 244,400 (197,700–310,500) | 294,500 (267,400–329,000) | 1.22 | 0.83 |
| `native_codecs_parse_50k_stream/nquads_50k_buffered` | 395,700 (299,400–451,500) | 281,400 (201,700–314,100) | 284,900 (249,600–311,000) | 1.39 | 0.99 |
| `native_codecs_parse_50k_stream/nquads_50k_streamed` | 309,100 (225,900–355,000) | 296,000 (251,800–329,900) | 299,900 (270,900–377,000) | 1.03 | 0.99 |
| `native_codecs_parse_reifiers/2000` | 15,050 (10,910–16,790) | 15,620 (13,610–17,920) | 17,450 (13,290–17,790) | 0.86 | 0.90 |
| `native_codecs_parse_reifiers/50000` | 557,700 (406,400–718,700) | 398,200 (310,300–501,300) | 469,700 (368,000–567,500) | 1.19 | 0.85 |

Against `seq`, the standing pool is faster in 14 rows with separate ranges and
slower in 2, the seminaive recursions at 16 and 96. The ranges overlap in the
other 47 rows, and some of those medians are slower on the standing pool.

Against the scoped pool, the standing pool is faster in 4 rows with separate
ranges and slower in 4, and the ranges overlap in the other 55. The gain that
supports the unsafe module is the BLAKE3 split from 256 KiB to 4 MiB, by 3.6 to
23 times. At 256 KiB and 1 MiB the scoped pool is slower than `seq`, so only
the standing pool gives that caller a gain there. The four slower rows are the
64 KiB split, one query and two frame widths, by 1.03 to 1.33 times. Three
rounds on a busy host do not settle a difference of that size.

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

The two ranges overlap in every row, so this run shows no difference between
the crate and the plain loop in WebAssembly.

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
- **The scoped pool starts threads for each piece of work.** Use the standing
  pool for short, repeated calls such as the 256 KiB BLAKE3 split.
- **A broadcast is refused inside a plan** with `PoolError::BroadcastInsidePlan`.
  Call it from outside the pool or from inside `install`.
- **A scoped broadcast does not wait for a worker in use**, because two callers
  that each hold one worker could wait for each other. The caller calls again
  when the other work has ended. A standing pool waits and does not refuse.
- **The donor's default pool is gone.** A caller that creates no pool runs
  sequentially. That follows the contract, which gives each caller the choice
  of its pool.
