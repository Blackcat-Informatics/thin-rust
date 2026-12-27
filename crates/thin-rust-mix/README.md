<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-mix

Integer mixers: functions from one 64-bit word to the next. They make test
data that can be made again from its seed, and they spread the bits of a key.

The crate has no dependency, no feature and no unsafe code. It needs `core`
only and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-mix = "0.1"
```

## Example

```rust
use thin_rust_mix::{signed_unit_next, splitmix64_finalize, splitmix64_next, splitmix64_step};

// A stream from a seed.
let mut state = 1_234_567;
assert_eq!(splitmix64_next(&mut state), 6_457_827_717_110_365_317);

// A number from -1 to below 1 from the same stream.
let number = signed_unit_next(&mut state);
assert!((-1.0..1.0).contains(&number));

// A draw for an index, with no state to keep.
assert_ne!(splitmix64_step(7), splitmix64_step(8));

// Mixing at compile time.
const KEY: u64 = splitmix64_finalize(42);
assert_eq!(KEY, splitmix64_finalize(42));
```

## Items

| Item | What it does |
| --- | --- |
| `splitmix64_next` | Advances the `SplitMix64` generator, whose state is a counter |
| `splitmix64_step` | Mixes a word plus the increment. Use it for an index, or feed it its own result |
| `splitmix64_finalize` | Mixes a word without the increment |
| `signed_unit` | Turns a word into an `f64` from −1 to below 1 |
| `signed_unit_next`, `signed_unit_step` | Draw such a number from the first or the second stream |
| `signed_unit_nonzero`, `signed_unit_next_nonzero`, `signed_unit_step_nonzero` | The same, with a number of the caller in place of zero |
| `lcg64_next` | Advances a linear congruential generator with the multiplier of MMIX |
| `splitmix64_at(seed, index)` | The counter stream at a zero-based index |
| `fill_splitmix64`, `fill_signed_unit`, `fill_signed_unit_nonzero` | Advance the counter once per output slot and fill it directly |
| `GOLDEN_GAMMA`, `LCG64_MULTIPLIER`, `LCG64_MMIX_INCREMENT` | The constants |

The counter of `SplitMix64` and its increment are from Steele, Lea and Flood,
"Fast Splittable Pseudorandom Number Generators",
[OOPSLA 2014](https://doi.org/10.1145/2660193.2660195). The function that mixes
the counter is variant 13 of David Stafford's
["Better Bit Mixing"](https://zimbry.blogspot.com/2011/09/better-bit-mixing-improving-on.html).
The generator in the paper mixes with other constants and gives other outputs.
The outputs here are those that
[Rosetta Code](https://rosettacode.org/wiki/Pseudo-random_numbers/Splitmix64)
lists for `SplitMix64`.
The multiplier and increment of MMIX are from Knuth, "The Art of Computer
Programming", volume 2.

The two streams of `SplitMix64` differ after their first output. Choose one
and stay with it, because stored test data depends on the choice.

Every result has the same bits on every target, the numbers included. Nothing
here is secret: one output gives away the state. Take keys, tokens and
passwords from the operating system.

## Cost

A few arithmetic instructions per draw. No operation allocates, fails or
panics. [OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0`. The three complete license texts
accompany the crate.
