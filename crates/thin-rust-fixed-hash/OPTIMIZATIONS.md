<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-fixed-hash`

The cost of a hash is counted in AES rounds. A round is one instruction on
x86-64, two and an exclusive or on 64-bit Arm, and sixteen lookups in tables
elsewhere. See the [README](README.md) for the items.

## Resources

Build a map for trusted keys with a zero-sized state. Hash a whole byte key
with `hash_terminal` without allocating.

## Automatic

- An integer costs one round, and the end of a key two more.
- A slice costs one round up to 16 bytes and two up to 32. A longer one runs on four
  lanes that do not wait for each other, with one round in each lane for every
  64 bytes and seven rounds after them.
- A whole key of `hash_terminal` with 0 to 16 bytes takes no AES round: the folded
  multiply alone computes it. A whole key of over 32 bytes ends in one fold after
  the AES lanes.
- With `std`, x86-64 and little-endian 64-bit Arm take the AES instructions where the
  processor has them. The standard library is asked once, and each later key reads a
  stored byte.
- The keys and the tables are computed at compile time.

## Opt-in

- State the AES instructions in the build target, with `-C target-cpu=native` or
  `-C target-feature=+aes`. The check at run time and the tables then leave the
  program. No `x86-64` level contains them.
- Without `std` that is the only way to the instructions. A build without `std` whose
  target does not state them takes the tables, also on a processor that has them.
- Hash through a map, `hash_one` or `FixedState::hash_one`. They check for the
  instructions once for each key. A caller that drives a `FixedHasher` itself pays
  for a check in each call of `write`, `write_u64`, `finish` and the others.
- Hash a slice that is the whole key of a table with `FixedHasher::hash_terminal`.
- Pack several short fields into one `u128` with `pack_short_bytes`, and write the
  lengths as one integer beside it.
- Give a map its capacity at the start. That saves the hash of every key each time
  the map would grow.

## Maximum throughput

Every figure of the programs below is a ratio of times or of retired instructions,
and below 1 this crate is the faster side. The figures belong to these programs and
carry over to no other program without a measurement.

One program holds all sides, each as a path dependency of its own: this crate, the
same source on its tables alone, a hasher built from the folded multiply alone, and
the default hasher of the standard library. The hasher of the folded multiply is this
crate at revision `71f7d05`. The builds are `cargo build --release` with
`opt-level = 3` and `lto = false`, each once with 16 code generation units, which is
the setting of Cargo itself, and once with one unit.

| Form | Build |
| --- | --- |
| Found at run time | `-C target-cpu=x86-64`, with `std` |
| Stated by the target | `-C target-cpu=native` |
| Tables, x86-64 | `-C target-cpu=x86-64`, without `std` |
| WebAssembly | `wasm32-unknown-unknown`, run by the Node.js that reports `v27.0.0-alpha.0.5.0`, with `--no-liftoff` |

Each row is a loop that is never inlined into its caller, with one copy for each
side. It goes round 1,024 keys that are made before the timing, so the length of
every key is known at run time alone.

| Rows | What one turn does |
| --- | --- |
| Find | One lookup of a key that a `HashMap` of 1,024 entries holds. |
| Hash | One `hash_one` of a key that goes through `black_box`. The next one does not wait for it. |
| Chain | One `hash_one` whose lowest bit chooses the next key, so each hash waits for the one before. |
| Driven | One hasher from `build_hasher`, which the caller gives the key and asks for the hash. |
| Whole key | One call of `hash_terminal`, as in the hash rows. |

A name is a `String` of 26 bytes, `http://example.org/i/` and five digits. A `u64`
counts up from zero. The other keys are random bytes in one `write`.

A time is the median of the ratio over 401 alternating pairs of batches. A range holds
the medians of three runs of each build that its column names, and of both builds
where it names none.

### The AES instructions against the tables

| Work | Found at run time | Instructions | Stated by the target | Instructions |
| --- | --- | --- | --- | --- |
| Find, name | 0.22 to 0.31 | 0.26 | 0.27 to 0.30 | 0.24 |
| Find, `u64` | 0.27 to 0.34 | 0.34 | 0.17 to 0.18 | 0.35 |
| Hash, `u64` | 0.18 to 0.22 | 0.16 | 0.05 to 0.06 | 0.16 |
| Hash, 8 bytes | 0.18 to 0.27 | 0.18 | 0.08 to 0.09 | 0.17 |
| Hash, 16 bytes | 0.19 to 0.26 | 0.17 | 0.08 to 0.09 | 0.15 |
| Hash, 26 bytes | 0.12 to 0.18 | 0.12 | 0.05 | 0.10 |
| Hash, 64 bytes | 0.07 to 0.10 | 0.07 | 0.03 to 0.04 | 0.09 |
| Hash, 400 bytes | 0.05 to 0.06 | 0.06 | 0.03 to 0.04 | 0.09 |
| Chain, `u64` | 0.60 to 0.69 | 0.18 | 0.28 to 0.60 | 0.13 |
| Chain, 8 bytes | 0.59 to 0.67 | 0.21 | 0.32 to 0.33 | 0.19 |
| Chain, 16 bytes | 0.55 to 0.65 | 0.19 | 0.28 to 0.32 | 0.18 |
| Chain, 26 bytes | 0.49 to 0.59 | 0.14 | 0.27 to 0.28 | 0.12 |
| Chain, 64 bytes | 0.24 to 0.34 | 0.07 | 0.12 to 0.14 | 0.12 |
| Chain, 400 bytes | 0.14 to 0.18 | 0.06 | 0.08 to 0.09 | 0.11 |
| Driven, `u64` | 0.30 to 0.36 | 0.28 | 0.05 | 0.16 |
| Driven, name | 0.20 to 0.26 | 0.22 | 0.04 | 0.09 |
| Whole key, 8 bytes | 0.93 to 0.97 | 0.96 | 0.92 to 1.07 | 0.84 |
| Whole key, 16 bytes | 0.93 to 0.96 | 0.93 | 0.94 to 1.08 | 0.82 |
| Whole key, 26 bytes | 0.14 to 0.20 | 0.22 | 0.10 to 0.20 | 0.11 |
| Whole key, 40 bytes | 0.10 | 0.10 | 0.06 | 0.10 |
| Whole key, 64 bytes | 0.10 to 0.12 | 0.10 | 0.06 | 0.11 |
| Whole key, 400 bytes | 0.06 | 0.07 | 0.03 to 0.04 | 0.10 |

The instructions win every row that takes an AES round. Whole keys of 8 and 16 bytes
take none: both sides run the same steps there, and a difference between them is no
gain of the instructions. The table side of the second build is the same source with
its choice fixed to the tables. The instructions retired are those of the builds with
one unit.

### 64-bit Arm

These are medians in nanoseconds for one round over 1,024 keys, or for one whole key,
with the 95 percent interval that the benchmark prints in brackets. The default hasher
is that of the run with the AES instructions.

| Work | AES instructions | Tables | Ratio | Default hasher |
| --- | --- | --- | --- | --- |
| Hash, names | 3,342 (3,339 to 3,345) | 18,730 (18,730 to 18,740) | 0.18 | 11,580 (11,570 to 11,590) |
| Find, names | 10,010 (9,999 to 10,020) | 24,070 (24,060 to 24,070) | 0.42 | 19,220 (19,200 to 19,220) |
| Hash, numbers | 1,669 (1,668 to 1,671) | 7,369 (7,367 to 7,371) | 0.23 | 6,700 (6,687 to 6,709) |
| Find, numbers | 3,763 (3,759 to 3,767) | 9,075 (9,067 to 9,086) | 0.41 | 9,053 (9,045 to 9,059) |
| Hash, triples | 3,572 (3,569 to 3,573) | 15,130 (15,110 to 15,130) | 0.24 | 10,390 (10,300 to 10,400) |
| Find, triples | 6,228 (6,226 to 6,231) | 17,190 (17,180 to 17,200) | 0.36 | 12,920 (12,920 to 12,920) |
| Whole key, 16 bytes | 3.037 (3.034 to 3.043) | 2.209 (2.208 to 2.21) | 1.37 | – |
| Whole key, 26 bytes | 4.127 (4.108 to 4.212) | 11.87 (11.87 to 11.87) | 0.35 | – |
| Whole key, 64 bytes | 5.131 (5.129 to 5.134) | 33.11 (33.07 to 33.16) | 0.15 | – |
| Whole key, 256 bytes | 11.2 (11.2 to 11.2) | 77.9 (77.81 to 77.96) | 0.14 | – |
| Whole key, 4,096 bytes | 138.4 (138.3 to 138.4) | 1,003 (1,002 to 1,004) | 0.14 | – |

With the instructions a lookup takes 36 to 42 percent of the time of the tables and a
hash 18 to 24 percent. A whole key of 16 bytes takes no AES round and runs the same
source on both sides, and still took 37 percent more time in the run with
them. No cause is
proved.

The machine is a hosted CI runner of the type `ubuntu-24.04-arm` with the image
`ubuntu24-arm64/20261213.212`, on one thread with rustc 1.103.0-nightly
(6f5af70d5) and the default build target, which does not state the instructions. The log
does not name the processor. The figures are from run `52033164022`, which ran before
the form under "Where a long slice loads its keys"; the Arm code of a whole hash has the
same instruction counts after it. The CI job
`NEON kernels` compares the paths and times them again on every change, in one benchmark
run with `std` and one without it.

### The check at run time

The check is one load and one branch. Against the same x86-64 build with the answer
fixed, it adds 3 or 4 instructions to a hash of `hash_one` and 6 to 11 to a driven
hasher. In time it adds 0.1 to 0.8 ns to an independent hash, up to 1.4 ns to a driven
hasher with one name, and nothing measurable to a chain.

A build that finds the instructions at run time also calls a function for each piece of
work, where a build that states them has the rounds inline. Both together cost this
much against `-C target-feature=+aes`, as the difference of medians in five runs of
each build:

| Work | More time, in nanoseconds |
| --- | --- |
| Hash, `u64` | 1.2 to 1.8 |
| Hash, 26 bytes | 0.6 to 2.4 |
| Chain, `u64` | -0.3 to 0.4 |
| Driven, `u64` | 2.5 to 3.9 |
| Driven, name | 5.6 to 6.5 |

### Against the default hasher of the standard library

The default hasher is `RandomState`. Its own speed depends on how the build compiles
it, so each setting has a column. With one unit the compiler sets its `write` inline in
the loops of these programs, and with 16 it calls it: a hash of a `u64` retires 91
instructions in the first build and 148 in the second.

| Work | Found at run time, 1 unit | 16 units | Stated by the target, 1 unit | 16 units |
| --- | --- | --- | --- | --- |
| Find, name | 0.38 to 0.48 | 0.33 to 0.39 | 0.44 to 0.46 | 0.37 |
| Find, `u64` | 0.37 to 0.43 | 0.27 to 0.33 | 0.40 to 0.43 | 0.29 to 0.30 |
| Hash, `u64` | 0.27 to 0.31 | 0.20 to 0.23 | 0.13 | 0.08 |
| Hash, 8 bytes | 0.33 to 0.49 | 0.28 | 0.23 to 0.24 | 0.18 to 0.19 |
| Hash, 16 bytes | 0.31 to 0.44 | 0.23 to 0.30 | 0.17 to 0.21 | 0.16 to 0.17 |
| Hash, 26 bytes | 0.20 | 0.17 to 0.23 | 0.11 | 0.09 to 0.11 |
| Hash, 64 bytes | 0.23 to 0.29 | 0.21 to 0.22 | 0.21 to 0.24 | 0.20 to 0.22 |
| Hash, 400 bytes | 0.10 to 0.11 | 0.11 to 0.14 | 0.13 to 0.14 | 0.12 to 0.13 |
| Chain, `u64` | 0.92 | 0.87 to 0.93 | 0.57 to 0.61 | 0.63 to 0.66 |
| Chain, 8 bytes | 1.07 to 1.11 | 0.90 to 1.09 | 0.88 to 0.92 | 0.75 to 0.86 |
| Chain, 16 bytes | 0.77 to 0.91 | 0.80 to 0.91 | 0.66 to 0.75 | 0.68 to 0.71 |
| Chain, 26 bytes | 0.72 to 0.90 | 0.88 | 0.64 to 0.66 | 0.61 to 0.65 |
| Chain, 64 bytes | 0.73 to 0.87 | 0.86 | 0.73 to 0.74 | 0.73 to 0.76 |
| Chain, 400 bytes | 0.34 to 0.36 | 0.33 to 0.34 | 0.30 to 0.32 | 0.28 to 0.32 |
| Driven, `u64` | 0.44 to 0.46 | 0.49 to 0.52 | 0.12 to 0.14 | 0.12 to 0.13 |
| Driven, name | 0.45 to 0.56 | 0.41 to 0.46 | 0.11 to 0.12 | 0.11 to 0.12 |

| Work | Tables, x86-64, 1 unit | 16 units | WebAssembly, 1 unit | 16 units |
| --- | --- | --- | --- | --- |
| Find, name | 1.72 to 1.74 | 1.29 to 1.50 | 1.48 to 1.50 | 1.18 to 1.27 |
| Find, `u64` | 1.30 to 1.38 | 0.95 to 0.96 | 1.39 to 1.42 | 1.09 to 1.11 |
| Hash, `u64` | 1.46 to 1.47 | 0.94 to 1.06 | 1.57 to 1.60 | 1.07 to 1.16 |
| Hash, 8 bytes | 1.73 to 1.77 | 1.45 to 1.51 | 1.95 | 1.62 to 1.72 |
| Hash, 16 bytes | 1.46 to 1.48 | 1.23 to 1.25 | 1.72 to 1.73 | 1.44 to 1.46 |
| Hash, 26 bytes | 1.67 to 1.68 | 1.40 to 1.45 | 1.80 to 1.88 | 1.60 to 1.65 |
| Hash, 64 bytes | 3.19 to 3.20 | 2.80 to 3.06 | 4.72 to 5.33 | 4.71 to 4.73 |
| Hash, 400 bytes | 1.96 to 2.09 | 2.04 to 2.36 | 3.49 to 3.92 | 3.51 to 3.95 |
| Chain, `u64` | 1.25 to 1.35 | 1.20 to 1.36 | 1.26 to 1.43 | 1.27 to 1.57 |
| Chain, 8 bytes | 1.63 to 1.66 | 1.46 to 1.62 | 1.69 to 1.70 | 1.59 to 1.65 |
| Chain, 16 bytes | 1.42 to 1.43 | 1.35 to 1.40 | 1.43 to 1.57 | 1.44 to 1.49 |
| Chain, 26 bytes | 1.53 | 1.50 | 1.62 to 1.68 | 1.59 to 1.62 |
| Chain, 64 bytes | 2.56 to 2.69 | 2.52 to 2.97 | 3.86 to 4.54 | 3.82 to 4.44 |
| Chain, 400 bytes | 1.99 to 2.09 | 2.03 to 2.05 | 3.45 to 3.73 | 3.28 to 3.72 |
| Driven, `u64` | 1.42 to 1.48 | 1.43 to 1.48 | 1.57 to 1.62 | 1.58 to 1.60 |
| Driven, name | 1.93 to 2.13 | 1.91 to 2.17 | 2.15 | 2.14 to 2.15 |

On x86-64 with the instructions, every row but the chain of 8 bytes takes less time than
the default hasher in each run. That chain takes 0.90 to 1.11 times the time where the
instructions are found at run time.

On the tables and in WebAssembly the default hasher is faster for texts in both builds,
and with one unit for every row: a lookup of a name takes 1.72 to 1.74 times its time on
the tables and 1.48 to 1.50 times in WebAssembly, and a lookup of a `u64` 1.30 to 1.38
and 1.39 to 1.42 times.

### Against the folded multiply alone

A hasher built from the folded multiply needs no AES round and is the measure of what
this function costs where it loses.

| Work | Found at run time | Stated by the target | Tables, x86-64 | WebAssembly |
| --- | --- | --- | --- | --- |
| Find, name | 0.62 to 0.82 | 0.69 to 0.77 | 2.44 to 2.87 | 1.25 to 1.31 |
| Find, `u64` | 1.16 to 1.21 | 1.10 to 1.14 | 3.60 to 4.14 | 1.94 to 1.99 |
| Hash, `u64` | 1.72 to 2.01 | 0.74 to 0.77 | 8.43 to 9.24 | 2.67 to 2.75 |
| Hash, 8 bytes | 0.83 to 0.98 | 0.50 to 0.69 | 3.47 to 5.00 | 1.83 to 1.92 |
| Hash, 16 bytes | 0.81 to 1.18 | 0.51 to 0.78 | 3.88 to 5.48 | 1.88 to 1.95 |
| Hash, 26 bytes | 0.53 to 0.61 | 0.27 to 0.34 | 3.57 to 4.49 | 1.72 |
| Hash, 64 bytes | 0.67 to 0.71 | 0.58 to 0.66 | 8.23 to 9.86 | 3.90 to 4.17 |
| Hash, 400 bytes | 0.36 to 0.40 | 0.36 to 0.40 | 6.67 to 7.28 | 3.02 to 3.31 |
| Chain, `u64` | 1.53 to 1.63 | 1.49 to 1.51 | 2.38 to 2.70 | 1.89 to 2.29 |
| Chain, 8 bytes | 1.35 to 1.45 | 1.28 to 1.29 | 2.16 to 2.29 | 1.63 to 1.91 |
| Chain, 16 bytes | 1.23 to 1.34 | 1.14 to 1.15 | 2.05 to 2.17 | 1.58 to 1.98 |
| Chain, 26 bytes | 1.03 to 1.22 | 1.00 to 1.03 | 2.08 to 2.34 | 1.56 to 1.64 |
| Chain, 64 bytes | 1.35 to 1.43 | 1.35 to 1.37 | 4.19 to 5.76 | 3.36 to 3.91 |
| Chain, 400 bytes | 0.80 to 0.85 | 0.76 to 0.79 | 4.76 to 6.03 | 2.84 to 3.20 |
| Driven, `u64` | 2.75 to 3.10 | 0.76 to 0.82 | 8.48 to 9.41 | 2.66 to 2.74 |
| Driven, name | 1.01 to 1.29 | 0.28 to 0.31 | 4.39 to 4.98 | 1.76 to 1.77 |
| Whole key, 8 bytes | 0.91 to 0.97 | 0.87 to 1.14 | 1.01 to 1.04 | 0.88 to 0.96 |
| Whole key, 16 bytes | 0.93 to 0.94 | 0.90 to 1.17 | 1.00 | 0.89 to 0.96 |
| Whole key, 26 bytes | 0.57 to 0.72 | 0.31 to 0.73 | 3.55 to 4.12 | 1.80 to 1.81 |
| Whole key, 40 bytes | 0.64 to 0.72 | 0.57 to 0.83 | 6.51 to 6.64 | 3.44 to 3.55 |
| Whole key, 64 bytes | 0.65 to 0.70 | 0.57 to 0.86 | 6.66 to 6.76 | 3.46 to 3.70 |
| Whole key, 400 bytes | 0.38 to 0.41 | 0.38 to 0.41 | 6.12 to 6.55 | 2.90 to 2.95 |

A second program, built for `native` with one unit, gave 1.55 times for a chain of
`u64`, 1.31 for one of 16 bytes and 1.09 for one of 26 bytes. The cause of the
difference is not established.

With the instructions, texts win and dependent work loses:

- A lookup of a name takes 62 to 82 percent of the time.
- A lookup of a `u64` takes 16 to 21 percent more time where the instructions are found
  at run time, 10 to 14 percent more on `native`, and 21 percent more with `+aes` alone on
  the baseline target.
- A chain takes as much time or more for every key but that of 400 bytes: up to 1.63 times at run
  time and up to 1.51 times where the target states the instructions.
- A hash of a `u64` takes 1.72 to 2.01 times the time, and a caller that drives a hasher
  with one `u64` pays 2.75 to 3.10 times, where the instructions are found at run time.
  Both take less time where the target states them.

Without the instructions this function loses every row but short whole keys. One value
on every target costs a build on the tables 2.4 to 2.9 times the time for a lookup of a
name on x86-64, and 1.25 to 1.31 times in WebAssembly. A lookup of a `u64` takes 3.6 to
4.1 times the time on x86-64 and 1.9 to 2.0 times in WebAssembly.

### Where a long slice loads its keys

Where the x86-64 target states the instructions, the hash stands inline in the loop of its
caller. The path for over 32 bytes then loads its keys itself, through a pointer that
the compiler cannot see through, and is marked as cold. Without that the compiler loads
all its keys before the loop and again after each call in it, as after the comparison of
a lookup.

This is the time of that form divided by the time of the same source with these keys as
plain constants, over six runs of both `native` builds:

| Work | Time | Instructions, 1 unit |
| --- | --- | --- |
| Find, name | 0.83 to 0.95 | 82 against 93 |
| Hash, 8 bytes | 1.05 to 1.24 | 31 against 31 |
| Hash, 16 bytes | 1.00 to 1.55 | 27 against 25 |
| Hash, 26 bytes | 0.89 to 1.00 | 22 against 23 |
| Hash, 64 bytes | 1.15 to 1.38 | 58 against 49 |
| Hash, 400 bytes | 0.99 to 1.03 | 134 against 134 |

So a lookup of a name gains, and a loop that does nothing but hash keys of 16 or 64
bytes loses. A chain of short keys takes the same time in both forms. With the long path
in a function of its own, a lookup gained as much, and a hash of 64 bytes took 1.76 to
1.99 times the time.

One loss to the donor's implementation of this function stays. Both were built with the
same flags, with 16 units, and timed in alternating pairs. With one unit the lookup of a
name on `native` takes 1.10 times the time:

| Work | `native`, time | `native`, instructions | `+aes`, time | `+aes`, instructions |
| --- | --- | --- | --- | --- |
| Find, name | 1.09 (1.05 to 1.11) | 75.1 against 68.1 | 0.93 | 79.1 against 76.1 |
| Find, `u64` | 1.00 | – | 0.99 | – |
| Hash, 8 bytes | 0.88 | 31 against 34 | 0.94 | 31 against 34 |
| Hash, 16 bytes | 0.95 | 27 against 29 | 0.92 | 27 against 29 |
| Hash, 26 bytes | 0.96 | 22 against 21 | 0.97 | 25 against 24 |
| Hash, 64 bytes | 0.85 | 58 against 65 | 0.97 | 65 against 66 |
| Chain, `u64` | 1.00 | 8.4 against 8.4 | 1.00 | 10.5 against 10.5 |
| Driven, `u64` | 1.00 | 13 against 13 | 1.00 | 14 against 14 |

A lookup of a name on `native` takes 1.09 times the donor's time, where it took 1.23
times with the keys as plain constants. Every other row takes the same time or less.
The donor calls its long path as a function. That form removes the loss of the lookup
here as well, at 0.99 times, and then a hash of 16 bytes takes 1.24 times the donor's
time and one of 26 bytes 1.82 times. The form kept loses 9 percent on one row and no
other.

### Retired instructions

These are the instructions here divided by those of the other hasher, in builds with one
unit. The first and the third column are for instructions found at run time.

| Work | x86-64, default hasher | Tables, default hasher | x86-64, folded multiply | WebAssembly, default hasher | WebAssembly, folded multiply |
| --- | --- | --- | --- | --- | --- |
| Find, name | 0.41 | 1.60 | 0.76 | 1.46 | 1.34 |
| Find, `u64` | 0.41 | 1.21 | 1.17 | 1.22 | 1.78 |
| Hash, `u64` | 0.21 | 1.31 | 1.46 | 1.63 | 2.64 |
| Hash, 8 bytes | 0.31 | 1.66 | 0.72 | 1.99 | 1.80 |
| Hash, 16 bytes | 0.23 | 1.39 | 0.71 | 1.75 | 1.84 |
| Hash, 26 bytes | 0.18 | 1.45 | 0.48 | 1.84 | 1.67 |
| Hash, 64 bytes | 0.23 | 3.41 | 0.54 | 5.04 | 3.79 |
| Hash, 400 bytes | 0.14 | 2.49 | 0.42 | 3.86 | 2.76 |
| Chain, `u64` | 0.14 | 0.78 | 1.44 | 0.89 | 2.91 |
| Chain, 26 bytes | 0.18 | 1.29 | 0.51 | 1.64 | 1.73 |

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread. Other work loaded it heavily, with a
load average of 25 to 62, so only ratios and differences of alternating runs are stated.

The instructions are counted with `perf stat -e instructions:u` as the difference
between a run and a run with half as many turns, with the median of three. The
WebAssembly counts use the flags `--single-threaded --no-liftoff --no-wasm-tier-up
--no-wasm-dynamic-tiering`.

The benchmark of the crate times it beside the default hasher. The second command times
the tables, unless the build target states the AES instructions. The names of the rows
state the form.

```sh
make bench CRATE=thin-rust-fixed-hash
cargo bench --locked --package thin-rust-fixed-hash \
  --bench thin-rust-fixed-hash-baseline --no-default-features
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for each of
  them.
- A `FixedHasher` is 16 bytes. A `FixedState` takes no space, where the default state
  of the standard library takes 16 bytes in each map.
- The tables take 4,096 bytes of the program. A program whose target states the AES
  instructions holds none of them.

## Trade-offs

- Fixed keys make every run alike and give no protection against chosen keys. A map
  that an opponent can fill needs a random seed.
- One value on every target costs the targets without AES instructions the time above.
  On the tables and in WebAssembly the default hasher of the standard library is faster
  for texts.
- A build without `std` takes the tables, unless its target states the AES
  instructions.
- A hasher that the caller drives checks for the instructions in each call.
- Values are a property of one release and must not be stored. `thin-rust-xxh64` and
  `thin-rust-fnv` keep theirs.
