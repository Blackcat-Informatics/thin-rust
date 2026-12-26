<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-fixed-hash`

The cost of a hash is counted in folded multiplies, each of which takes one
widening multiplication on a 64-bit target and four plain ones on a 32-bit
target. See the [README](README.md) for the items.

## Automatic

- An integer costs one fold, and the end of a key one more.
- A slice costs three folds up to 16 bytes and five up to 32. A longer one costs
  one fold for each 8 bytes and three more. The four lanes of a block, and the two
  words of a slice, do not wait for each other.
- The keys are computed at compile time.

## Opt-in

- Hash a slice that is the whole key of a table with `FixedHasher::hash_terminal`.
  A text that goes through its `Hash` implementation costs one more write, for the
  byte that ends it.
- Pack several short fields into one `u128` with `pack_short_bytes`, and write the
  lengths as one integer beside it.
- Give a map its capacity at the start. That saves the hash of every key each time
  the map would grow.

## Maximum throughput

The figures belong to the program below. They carry over to no other program
without a measurement.

One program holds all sides: this crate, the hasher of the PurRDF repository from
which the code moved, and the default hasher of the standard library. The module of
PurRDF is built from its source as a crate of its own, and both crates are path
dependencies of the program. The builds are release with `opt-level = 3`, full
link-time optimization and one code generation unit. The native forms set
`-C target-cpu=x86-64` and `-C target-cpu=native`. WebAssembly is
`wasm32-unknown-unknown`, run by the Node.js that reports `v27.0.0-alpha.0.5.0`.

Each row is a loop that is never inlined into its caller, with one copy for each
hasher. It goes round 1,024 keys that are made before the timing, so the length of
every text is known at run time alone.

| Rows | What one turn does |
| --- | --- |
| Hash | One hash of a key that goes through `black_box`. The next one does not wait for it. |
| Chain | One hash whose lowest bit chooses the next key, so each hash waits for the one before. |
| Find | One lookup of a key that a `HashMap` of 1,024 entries holds. |
| Insert | One insertion into a `HashMap` that has its capacity and is cleared after 1,024. |
| Whole key | One call of `hash_terminal`, as in the hash rows. |

A text is a `String` of random letters of the given length, or of 1 to 64 for
"mixed". A name is `http://example.org/i/` and five digits. A triple is three `u32`.
These are the key shapes of the tables in PurRDF.

### Against the default hasher of the standard library

The default hasher is `RandomState`. The first table gives medians in nanoseconds for
one turn, over 401 alternating pairs of batches. The columns of one build are from one
run. WebAssembly ran with `--no-liftoff`.

| Work | `x86-64` standard | `x86-64` here | `native` standard | `native` here | WebAssembly standard | WebAssembly here |
| --- | --- | --- | --- | --- | --- | --- |
| Hash, 12 bytes | 15.7 | 3.8 | 19.1 | 4.8 | 27.2 | 17.5 |
| Hash, 26 bytes | 16.1 | 4.9 | 24.0 | 6.8 | 30.5 | 22.6 |
| Hash, 64 bytes | 23.6 | 7.9 | 34.1 | 10.6 | 39.0 | 38.3 |
| Hash, 400 bytes | 78.6 | 26.0 | 113.7 | 36.8 | 130.7 | 153.0 |
| Hash, `u64` | 9.6 | 1.1 | 16.5 | 1.8 | 19.9 | 6.6 |
| Hash, triple | 17.9 | 2.3 | 23.5 | 3.5 | 28.4 | 13.7 |
| Find, name | 25.8 | 13.2 | 30.3 | 14.5 | 56.3 | 52.8 |
| Find, `u64` | 12.8 | 3.8 | 17.8 | 5.1 | 24.8 | 12.4 |
| Find, triple | 21.9 | 6.0 | 27.8 | 8.1 | 39.4 | 21.7 |

The next table gives the time here divided by the time of the default hasher, as the
median over the pairs in each of two runs, and the retired instructions here divided
by those of the default hasher.

| Work | `x86-64` time | `native` time | WebAssembly time | `x86-64` instructions | `native` instructions | WebAssembly instructions |
| --- | --- | --- | --- | --- | --- | --- |
| Hash, 5 bytes | 0.31 to 0.32 | 0.35 | 0.74 to 0.79 | 0.311 | 0.312 | 0.726 |
| Hash, 12 bytes | 0.24 to 0.25 | 0.25 | 0.62 to 0.68 | 0.257 | 0.249 | 0.632 |
| Hash, 26 bytes | 0.30 | 0.28 | 0.75 to 0.80 | 0.279 | 0.273 | 0.729 |
| Hash, 40 bytes | 0.40 | 0.37 to 0.38 | 1.12 to 1.17 | 0.431 | 0.383 | 1.163 |
| Hash, 64 bytes | 0.33 to 0.34 | 0.31 | 0.96 to 0.98 | 0.356 | 0.314 | 0.975 |
| Hash, 100 bytes | 0.38 to 0.39 | 0.36 to 0.37 | 1.22 | 0.394 | 0.348 | 1.251 |
| Hash, 400 bytes | 0.33 | 0.32 to 0.33 | 1.17 | 0.317 | 0.260 | 1.251 |
| Hash, `u64` | 0.12 | 0.11 | 0.33 to 0.35 | 0.111 | 0.117 | 0.341 |
| Hash, triple | 0.12 to 0.13 | 0.14 to 0.15 | 0.51 to 0.52 | 0.108 | 0.117 | 0.448 |
| Chain, 26 bytes | 0.61 | 0.55 to 0.56 | 0.87 | 0.274 | 0.268 | 0.733 |
| Chain, `u64` | 0.47 | 0.40 to 0.41 | 0.58 to 0.62 | 0.101 | 0.106 | 0.307 |
| Find, name | 0.51 | 0.48 | 0.93 to 0.94 | 0.412 | 0.404 | 0.880 |
| Find, 12 bytes | 0.49 | 0.47 to 0.49 | 0.87 | 0.418 | 0.409 | 0.788 |
| Find, mixed text | 0.51 | 0.48 | 1.01 to 1.02 | 0.464 | 0.439 | 0.975 |
| Find, `u64` | 0.30 to 0.31 | 0.28 to 0.29 | 0.50 | 0.298 | 0.306 | 0.506 |
| Find, triple | 0.26 to 0.28 | 0.27 to 0.30 | 0.55 to 0.57 | 0.232 | 0.238 | 0.467 |
| Insert, `u64` | 0.39 | 0.38 to 0.39 | 0.63 to 0.64 | 0.371 | 0.358 | 0.616 |
| Insert, triple | 0.34 to 0.35 | 0.39 to 0.40 | 0.65 to 0.66 | 0.312 | 0.305 | 0.578 |

On a 64-bit host a lookup takes about half the time or less. In WebAssembly it takes
half the time for integers and 6% to 7% less for names. Texts of 40, 100 and 400
bytes take 12% to 22% more time there than with the default hasher, and a lookup of a
mixed text 1% to 2% more.

### Against the source of the move

The hasher of PurRDF holds two functions with different values. A build whose target
has AES instructions uses one of them, and every other build the other. This crate
holds the second one alone, because one key must give one value on every target, and a
path with processor instructions has no place in it unless it gives that value too.

**The same function.** This is the time here divided by the time there, as the range of
two medians over 401 pairs, and the same for retired instructions. The `native` columns
take the second function of PurRDF by its name. The WebAssembly times are from two runs
with `--no-liftoff` and two with no flag.

| Work | `x86-64` time | `native` time | WebAssembly time | `x86-64` instructions | `native` instructions | WebAssembly instructions |
| --- | --- | --- | --- | --- | --- | --- |
| Hash, 5 bytes | 1.00 to 1.01 | 1.06 | 0.91 to 1.07 | 0.983 | 1.000 | 1.052 |
| Hash, 12 bytes | 1.03 | 1.07 | 0.98 to 1.03 | 1.019 | 1.021 | 1.050 |
| Hash, 16 bytes | 1.03 to 1.04 | 1.06 to 1.07 | 0.99 to 1.04 | 1.019 | 1.021 | 1.092 |
| Hash, 26 bytes | 0.95 | 0.89 to 0.91 | 0.92 to 0.97 | 0.805 | 0.857 | 0.883 |
| Hash, 40 bytes | 0.95 to 0.97 | 0.76 | 0.94 to 0.99 | 0.897 | 0.827 | 0.944 |
| Hash, 64 bytes | 0.96 | 0.75 to 0.76 | 0.94 to 0.98 | 0.897 | 0.827 | 0.937 |
| Hash, 100 bytes | 0.96 | 0.62 to 0.63 | 0.96 to 0.99 | 0.923 | 0.829 | 0.954 |
| Hash, 400 bytes | 0.98 to 0.99 | 0.44 to 0.45 | 0.96 to 0.98 | 0.964 | 0.803 | 0.985 |
| Hash, mixed text | 0.96 to 0.97 | 0.80 | 0.93 to 1.00 | 0.892 | 0.856 | 0.939 |
| Hash, `u64` | 1.00 | 1.00 | 1.00 | 1.000 | 1.000 | 1.051 |
| Hash, triple | 1.00 | 1.00 | 1.00 | 1.000 | 1.000 | 1.033 |
| Chain, 12 bytes | 0.99 | 1.01 | 0.99 | 1.062 | 1.068 | 1.020 |
| Chain, 26 bytes | 0.98 | 0.72 to 0.73 | 0.97 to 0.98 | 0.800 | 0.853 | 0.920 |
| Chain, mixed text | 0.98 to 0.99 | 0.72 | 0.97 to 0.99 | 0.894 | 0.857 | 0.949 |
| Chain, `u64` | 1.00 | 1.00 | 1.00 | 1.000 | 1.000 | 1.035 |
| Find, name | 0.96 to 0.99 | 0.88 to 0.93 | 0.94 to 0.98 | 0.880 | 0.915 | 0.942 |
| Find, 12 bytes | 1.01 to 1.02 | 0.99 to 1.09 | 0.93 to 1.02 | 0.973 | 0.962 | 0.991 |
| Find, mixed text | 0.97 to 0.99 | 0.86 | 0.96 to 1.00 | 0.925 | 0.902 | 0.960 |
| Find, `u64` | 1.00 to 1.01 | 0.99 to 1.00 | 1.00 | 1.000 | 1.000 | 1.011 |
| Find, triple | 1.00 | 1.00 | 1.00 | 1.000 | 1.000 | 1.016 |
| Insert, `u64` | 1.00 | 1.00 | 1.00 | 1.000 | 1.000 | 1.018 |
| Insert, triple | 1.00 | 1.00 | 1.00 | 1.000 | 1.000 | 1.003 |
| Whole key, 26 bytes | 0.95 | 0.91 to 0.98 | 0.88 to 0.91 | 0.851 | 0.891 | 0.891 |
| Whole key, 40 bytes | 0.92 | 0.72 to 0.73 | 0.95 to 0.96 | 0.902 | 0.781 | 0.955 |
| Whole key, 400 bytes | 0.99 | 0.48 to 0.49 | 0.99 to 1.01 | 0.968 | 0.804 | 0.994 |
| Whole key, mixed | 0.95 | 0.81 | 0.93 to 0.96 | 0.912 | 0.827 | 0.933 |
| `pack_short_bytes`, 0 to 16 bytes | 0.95 to 0.96 | 0.93 | 0.97 to 0.98 | 0.973 | 0.936 | 0.988 |

Texts over 16 bytes take less time here in each build of this program, but for a whole
key of 400 bytes in WebAssembly, with up to 1% more. Texts of up to 16 bytes that are
hashed one after another take up to 4% more time on `x86-64`, up to 7% more on `native`
and up to 7% more in WebAssembly. In a chain of texts of 12 bytes the difference is at
most 1%. Three other forms of the code were tried against that loss: the lanes out of
line, a hint to inline `hash_one`, and forced inlining of it. The hint changed no
instruction count, the first made texts of 40 to 100 bytes take 9% to 18% more time
than there on `x86-64`, and the last raised the instructions for these short texts by
11% to 12%. No cause is proved.

**The function with AES instructions.** A `native` build of PurRDF uses it on this
machine. This is the time here divided by the time of that function, as the range of two
medians over 401 pairs in the `native` build, and the same for retired instructions.

| Work | Time | Instructions |
| --- | --- | --- |
| Hash, 12 bytes | 1.64 to 1.65 | 1.324 |
| Hash, 26 bytes | 2.96 to 3.01 | 2.276 |
| Hash, 64 bytes | 1.32 to 1.45 | 1.382 |
| Hash, 400 bytes | 1.87 to 1.88 | 1.250 |
| Hash, `u64` | 1.11 | 1.000 |
| Hash, triple | 1.64 to 1.65 | 1.120 |
| Whole key, 26 bytes | 2.87 to 2.92 | 2.192 |
| Whole key, mixed | 1.47 to 1.50 | 1.241 |
| Chain, 12 bytes | 0.83 to 0.84 | 1.343 |
| Chain, 26 bytes | 0.96 | 2.370 |
| Chain, mixed text | 0.80 to 0.81 | 1.549 |
| Chain, `u64` | 0.66 to 0.67 | 1.000 |
| Find, name | 1.31 to 1.54 | 1.327 |
| Find, 12 bytes | 1.04 to 1.06 | 1.063 |
| Find, mixed text | 1.04 to 1.05 | 1.198 |
| Find, `u64` | 1.03 | 1.250 |
| Find, triple | 0.99 to 1.01 | 1.082 |
| Insert, `u64` | 0.86 to 0.87 | 1.028 |
| Insert, triple | 0.97 to 0.98 | 1.029 |

A build with AES instructions therefore loses speed by the move where many texts are
hashed one after another, up to three times the time for 26 bytes, and 31% to 54% in a
lookup of names. It gains where each hash waits for the one before. No other path with
processor instructions was tried.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3
and rustc 1.103.0-nightly (47a8f579a), one thread. Other work loaded it heavily, with a
load average of 20 to 36, so the times are higher and more scattered than on a quiet
machine. Compare the columns of one build with each other, not one build with the next.

The instructions are counted with `perf stat -e instructions:u` as the difference
between a run and a run with half as many turns, with the median of three. The
WebAssembly counts use the flags `--single-threaded --no-liftoff --no-wasm-tier-up
--no-wasm-dynamic-tiering`.

The benchmark of the crate times it beside the default hasher.

```sh
make bench CRATE=thin-rust-fixed-hash
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero for each of
  them.
- A `FixedHasher` is 8 bytes. A `FixedState` takes no space, where the default state of
  the standard library takes 16 bytes in each map.

## Trade-offs

- Fixed keys make every run alike and give no protection against chosen keys. A map
  that an opponent can fill needs a random seed, and pays for it with the time above.
- One function on every target forgoes the AES instructions of the processors that have
  them.
- For long texts in WebAssembly the default hasher of the standard library is faster.
- The function may change between releases. `thin-rust-xxh64` and `thin-rust-fnv` keep
  theirs, for a value that is stored.
