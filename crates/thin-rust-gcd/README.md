<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-gcd

The greatest common divisor of two `u128` values, as one `const` function. It
has no dependencies, links `core` only, allocates nothing and builds for
`wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-gcd = "0.1.0"
```

## Example

```rust
use thin_rust_gcd::gcd;

// Two strides can put elements a distance apart only if this divides it.
assert_eq!(gcd(96, 160), 32);
assert_eq!(gcd(0, 96), 96);
assert_eq!(gcd(u128::MAX, u128::MAX - 1), 1);
```

`gcd(0, 0)` is 0 and every pair has an answer. The running time depends on the
values, so do not use it on secrets. It holds no wide or arbitrary-precision
arithmetic.
