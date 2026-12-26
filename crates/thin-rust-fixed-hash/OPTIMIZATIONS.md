<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-fixed-hash`

The cost of a hash is counted in AES rounds. A round is one instruction on
x86-64, two and an exclusive or on 64-bit Arm, and sixteen lookups in tables
elsewhere. See the [README](README.md) for the items.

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

Every figure is a ratio of times or of retired instructions, and below 1 this crate
is the faster side. The figures belong to the programs below and carry over to no
other program without a measurement.

One program holds all sides, each as a path dependency of its own: this crate, the
same source on its tables alone, a hasher built from the folded multiply alone, and
the default hasher of the standard library. The hasher of the folded multiply is this
crate at revision `71f7d05`. The builds are `cargo build --release` with the settings
of Cargo itself: `opt-level = 3`, `lto = false` and 16 code generation units.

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

A time is the median of the ratio over 401 alternating pairs of batches. Where two
numbers stand, they are from two runs.

### The AES instructions against the tables

| Work | Found at run time | Instructions retired | Stated by the target | Instructions retired |
| --- | --- | --- | --- | --- |
| Find, name | 0.23 | 0.26 | 0.35 | 0.31 |
| Find, `u64` | 0.28 to 0.34 | 0.36 | 0.30 to 0.32 | 0.29 |
| Hash, `u64` | 0.19 to 0.24 | 0.20 | 0.10 to 0.11 | 0.15 |
| Hash, 8 bytes | 0.17 to 0.26 | 0.21 | 0.13 to 0.14 | 0.19 |
| Hash, 16 bytes | 0.17 to 0.25 | 0.19 | 0.12 | 0.16 |
| Hash, 26 bytes | 0.11 to 0.14 | 0.15 | 0.06 to 0.09 | 0.12 |
| Hash, 64 bytes | 0.07 to 0.08 | 0.07 | 0.03 to 0.04 | 0.11 |
| Hash, 400 bytes | 0.05 to 0.06 | 0.06 | 0.03 to 0.04 | 0.11 |
| Chain, `u64` | 0.62 to 0.66 | 0.19 | 0.59 | 0.13 |
| Chain, 8 bytes | 0.57 to 0.66 | 0.20 | 0.56 to 0.57 | 0.18 |
| Chain, 16 bytes | 0.56 to 0.65 | 0.18 | 0.54 to 0.60 | 0.15 |
| Chain, 26 bytes | 0.58 | 0.14 | 0.47 to 0.51 | 0.11 |
| Chain, 64 bytes | 0.33 to 0.34 | 0.07 | 0.13 | 0.11 |
| Chain, 400 bytes | 0.13 to 0.18 | 0.06 | 0.08 to 0.11 | 0.11 |
| Driven, `u64` | 0.35 to 0.38 | 0.31 | 0.07 | 0.20 |
| Driven, name | 0.23 to 0.30 | 0.24 | 0.06 | 0.13 |
| Whole key, 8 bytes | 0.99 | 1.00 | 0.93 to 0.96 | 0.80 |
| Whole key, 16 bytes | 1.00 | 1.00 | 0.91 | 0.78 |
| Whole key, 26 bytes | 0.20 to 0.22 | 0.26 | 0.15 to 0.16 | 0.15 |
| Whole key, 40 bytes | 0.11 to 0.12 | 0.11 | 0.05 | 0.13 |
| Whole key, 64 bytes | 0.11 to 0.13 | 0.12 | 0.05 to 0.06 | 0.14 |
| Whole key, 400 bytes | 0.06 | 0.07 | 0.04 | 0.12 |

The instructions win every row that takes an AES round. Whole keys of 8 and 16 bytes
take none: both sides run the same steps there, and a difference between them is no
gain of the instructions. The table side of the second build
is the same source with its choice fixed to the tables.

These rows are of x86-64. The gain on 64-bit Arm is not measured. The `arm` job of the
workflow `rust.yml` times both forms there, in one benchmark run with `std` and one
without it.

### Against the default hasher of the standard library

The default hasher is `RandomState`.

| Work | Found at run time | Stated by the target | Tables, x86-64 | WebAssembly |
| --- | --- | --- | --- | --- |
| Find, name | 0.34 to 0.40 | 0.42 to 0.43 | 1.24 to 1.25 | 1.24 to 1.31 |
| Find, `u64` | 0.25 to 0.31 | 0.29 | 0.94 to 0.98 | 1.02 to 1.21 |
| Hash, `u64` | 0.17 to 0.19 | 0.09 | 0.83 to 0.88 | 0.92 to 1.05 |
| Hash, 8 bytes | 0.24 to 0.34 | 0.19 | 1.36 to 1.38 | 1.42 to 1.54 |
| Hash, 16 bytes | 0.17 to 0.20 | 0.14 | 1.20 to 1.22 | 1.32 to 1.34 |
| Hash, 26 bytes | 0.15 | 0.11 | 1.30 to 1.36 | 1.46 to 1.48 |
| Hash, 64 bytes | 0.19 | 0.18 | 2.96 to 2.98 | 4.33 to 4.36 |
| Hash, 400 bytes | 0.11 | 0.12 to 0.13 | 2.44 to 2.59 | 3.39 to 3.89 |
| Chain, `u64` | 0.93 to 0.94 | 0.61 to 0.64 | 1.16 to 1.21 | 1.41 to 1.57 |
| Chain, 8 bytes | 1.08 to 1.09 | 0.80 to 0.82 | 1.50 to 1.54 | 1.60 to 1.65 |
| Chain, 16 bytes | 0.88 to 0.91 | 0.68 | 1.34 to 1.35 | 1.43 to 1.45 |
| Chain, 26 bytes | 0.88 | 0.60 to 0.64 | 1.40 to 1.44 | 1.54 to 1.62 |
| Chain, 64 bytes | 0.86 | 0.65 to 0.69 | 2.98 to 3.23 | 4.10 to 4.33 |
| Chain, 400 bytes | 0.35 | 0.28 to 0.30 | 2.40 to 2.46 | 3.37 to 3.79 |
| Driven, `u64` | 0.34 to 0.35 | 0.10 to 0.11 | 0.99 to 1.00 | 1.21 to 1.30 |
| Driven, name | 0.37 to 0.40 | 0.11 to 0.12 | 1.38 to 1.39 | 1.38 to 1.62 |

On x86-64 with the instructions, a lookup of a name takes 34% to 43% of the time and
one of a `u64` 25% to 31%. A chain of keys of 8 bytes takes 8% to 9% more time where
the instructions are found at run time.

On the tables a lookup of a name takes 24% to 25% more time on x86-64, and 24% to 31%
more in WebAssembly. Keys of 64 and 400 bytes take 2.4 to 3.0 times the time on
x86-64 and 3.4 to 4.4 times in WebAssembly.

### Against the folded multiply alone

A hasher built from the folded multiply needs no AES round and is the measure of what
this function costs where it loses.

| Work | Found at run time | Stated by the target | Tables, x86-64 | WebAssembly |
| --- | --- | --- | --- | --- |
| Find, name | 0.63 to 0.80 | 0.70 to 0.81 | 2.37 to 2.66 | 1.35 to 1.40 |
| Find, `u64` | 1.07 to 1.12 | 1.03 to 1.04 | 3.54 to 3.56 | 2.16 to 2.17 |
| Hash, `u64` | 1.36 | 0.77 to 0.78 | 7.30 to 7.34 | 2.73 to 2.74 |
| Hash, 8 bytes | 0.84 to 0.88 | 0.49 | 3.78 to 4.88 | 2.02 |
| Hash, 16 bytes | 0.80 to 0.93 | 0.45 to 0.46 | 4.72 to 4.85 | 2.05 |
| Hash, 26 bytes | 0.44 | 0.30 | 4.16 to 4.28 | 1.74 to 1.86 |
| Hash, 64 bytes | 0.57 to 0.60 | 0.49 to 0.51 | 8.00 to 8.26 | 3.96 to 4.06 |
| Hash, 400 bytes | 0.36 to 0.40 | 0.33 to 0.38 | 6.71 to 6.87 | 3.01 to 3.07 |
| Chain, `u64` | 1.57 to 1.63 | 1.51 to 1.52 | 2.39 to 2.56 | 2.31 to 2.33 |
| Chain, 8 bytes | 1.32 | 1.29 | 2.18 to 2.27 | 1.63 to 1.84 |
| Chain, 16 bytes | 1.25 to 1.34 | 1.15 to 1.16 | 2.22 | 1.59 |
| Chain, 26 bytes | 1.22 | 1.02 to 1.03 | 2.16 to 2.28 | 1.57 to 1.64 |
| Chain, 64 bytes | 1.34 to 1.43 | 1.33 to 1.35 | 4.43 to 5.43 | 3.36 to 3.62 |
| Chain, 400 bytes | 0.86 | 0.75 to 0.80 | 4.80 to 5.02 | 2.93 to 2.95 |
| Driven, `u64` | 2.53 | 0.86 to 0.88 | 7.34 to 7.85 | 2.77 to 2.78 |
| Driven, name | 0.96 to 1.12 | 0.33 to 0.35 | 3.92 to 4.13 | 1.78 to 1.79 |
| Whole key, 8 bytes | 1.00 | 1.00 | 1.00 | 0.87 to 0.89 |
| Whole key, 16 bytes | 1.00 to 1.02 | 1.00 | 1.02 | 0.85 to 0.89 |
| Whole key, 26 bytes | 0.86 to 1.12 | 0.51 to 0.56 | 3.53 to 3.75 | 1.66 to 1.79 |
| Whole key, 40 bytes | 0.71 to 1.20 | 0.61 to 0.62 | 6.38 to 6.49 | 3.39 to 3.74 |
| Whole key, 64 bytes | 0.69 to 1.16 | 0.63 to 0.69 | 6.49 to 6.55 | 3.39 to 3.58 |
| Whole key, 400 bytes | 0.38 to 0.53 | 0.37 to 0.39 | 6.11 to 6.37 | 2.91 to 3.04 |

With the instructions, texts win and dependent work loses:

- A lookup of a name takes 63% to 81% of the time.
- A lookup of a `u64` takes 7% to 12% more time where the instructions are found at run
  time and 3% to 4% more where the target states them.
- A chain takes 22% to 63% more time at run time and 2% to 52% more where the target
  states the instructions, for every key but that of 400 bytes.
- A caller that drives a hasher with one `u64` pays 2.5 times the time where the
  instructions are found at run time.
- Whole keys of 26, 40 and 64 bytes won one run and lost the other where the
  instructions are found at run time. No order is proved there.

Without the instructions this function loses every row but short whole keys. One value
on every target costs a build on the tables 2.4 to 2.7 times the time for a lookup of a
name on x86-64, and 1.4 times in WebAssembly. A lookup of a `u64` takes 3.5 to 3.6
times the time on x86-64 and 2.2 times in WebAssembly, and a hash of 64 bytes 8.0 to
8.3 times and 4.0 to 4.1 times.

### Retired instructions

These are the instructions here divided by those of the other hasher, where the
instructions are found at run time and in WebAssembly.

| Work | x86-64, default hasher | x86-64, folded multiply | WebAssembly, default hasher | WebAssembly, folded multiply |
| --- | --- | --- | --- | --- |
| Find, name | 0.32 | 0.72 | 1.27 | 1.46 |
| Find, `u64` | 0.30 | 1.14 | 0.95 | 2.06 |
| Hash, `u64` | 0.17 | 1.44 | 0.89 | 2.73 |
| Hash, 8 bytes | 0.28 | 0.73 | 1.46 | 1.86 |
| Hash, 16 bytes | 0.23 | 0.71 | 1.32 | 1.89 |
| Hash, 26 bytes | 0.19 | 0.52 | 1.47 | 1.71 |
| Hash, 64 bytes | 0.23 | 0.53 | 4.17 | 3.78 |
| Hash, 400 bytes | 0.14 | 0.42 | 3.68 | 2.76 |
| Chain, `u64` | 0.16 | 1.50 | 0.90 | 2.91 |
| Chain, 26 bytes | 0.18 | 0.52 | 1.48 | 1.73 |

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread. Other work loaded it heavily, with a
load average of 35 to 76, so only ratios of alternating pairs are stated.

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
  In WebAssembly the default hasher of the standard library is faster for texts.
- A build without `std` takes the tables, unless its target states the AES
  instructions.
- A hasher that the caller drives checks for the instructions in each call.
- Values are a property of one release and must not be stored. `thin-rust-xxh64` and
  `thin-rust-fnv` keep theirs.
