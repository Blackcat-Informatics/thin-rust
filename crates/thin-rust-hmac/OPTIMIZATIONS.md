<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-hmac`

The cost is that of the compressions of SHA-256. A short message under a new key takes
four, under a key already taken in two, and one iteration of PBKDF2 takes two. HKDF
takes four for the first step with a salt of up to 64 bytes and input key material of
up to 55. The second step takes two for its key and two for each block of output: the
first block with an `info` of up to 54 bytes, each later one with an `info` of up to 22,
since it also holds the block before it. A longer `info` adds a compression to the
block. See the [README](README.md) for the functions.

## Resources

Reuse one key with `finalize_reset` and supply the output slice for password
derivation. Allow stack space for clearing working state. Neither operation
allocates.

## Automatic

- With `std` the hash runs on the SHA-256 instructions of the processor where it has
  them, found at run time by `thin-rust-sha2`.
- `pbkdf2` takes in the password once. It keeps the two hash states behind the padded
  key and copies them for each iteration, which saves two of four compressions.
- The salt is taken in once, however many blocks the output has.
- `hkdf_expand` takes in the pseudorandom key once for all blocks of an output.
- Whole blocks of a message are read where they lie.

## Opt-in

- Keep one `Hmac` for all messages under a key and end each with `finalize_reset`. At
  32 bytes a message then takes about half the instructions of `hmac` on the portable path
  and 67 percent of them with the SHA extensions. A move of the value can leave a copy of
  its keyed states in memory, so keep it where `new` returned it.
- Pass a message to `update` in long parts. Each call of a method overwrites 3 KiB of the
  stack, which takes about 110 instructions.
- For several keys from one secret, call `hkdf_extract` once and `hkdf_expand` for each
  key. `hkdf` repeats the first step, four compressions for short inputs, in each call.
- Ask `pbkdf2` for at most 32 bytes. Each further block repeats all iterations, and an
  opponent who can test a guess on the first block does not pay for the others. Where
  more key material is needed, derive it from those 32 bytes with `hkdf_expand` and a
  different `info` for each key.
- Without `std`, state the instructions in the build target, such as
  `-C target-feature=+sha,+sse4.1,+ssse3` for x86-64 or `-C target-feature=+sha2` for
  64-bit Arm. Otherwise that build takes the portable path.

## Maximum throughput

A figure is the difference between a run and a run with half as many calls, for each
call: the median of nine. The key and the password have 32 bytes. The last row is the
hash of a long message, for each 128 bytes of it, and stands for two compressions with
nothing around them.

### Retired instructions

The load of the machine leaves these nearly as they are. They spread by less than
4.5 percent.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 1,478 | 16,624 | 20,967 |
| `hmac`, 256 bytes | 2,144 | 32,420 | 39,667 |
| `hmac`, 1,024 bytes | 4,004 | 79,556 | 95,594 |
| `hmac`, 16,384 bytes | 41,204 | 1,022,275 | 1,214,189 |
| Kept `Hmac`, 32 bytes | 987 | 8,623 | 10,752 |
| Kept `Hmac`, 256 bytes | 1,646 | 24,419 | 29,453 |
| Kept `Hmac`, 1,024 bytes | 3,506 | 71,569 | 85,379 |
| Kept `Hmac`, 16,384 bytes | 40,706 | 1,014,275 | 1,203,924 |
| `pbkdf2`, one iteration | 673 | 8,310 | 10,528 |
| Two compressions within a long message | 314 | 7,860 | 9,326 |

On the portable path an iteration takes 6 percent more instructions than two
compressions within a long message. With the SHA extensions, where the compressions are
short, the copies, the padding and the overwriting come to 53 percent of the
instructions.

### Cycles

User-mode cycles, with the second lowest and the second highest of the nine in
brackets.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 796 (762 to 835) | 2,929 (2,716 to 3,536) | 4,592 (4,185 to 4,915) |
| `hmac`, 256 bytes | 1,304 (1,272 to 1,336) | 5,701 (5,553 to 6,537) | 8,179 (7,665 to 9,444) |
| `hmac`, 1,024 bytes | 2,943 (2,837 to 3,008) | 13,862 (12,994 to 19,853) | 22,088 (19,144 to 25,303) |
| `hmac`, 16,384 bytes | 34,260 (34,093 to 34,378) | 182,520 (167,764 to 220,318) | 247,028 (207,514 to 282,800) |
| Kept `Hmac`, 32 bytes | 540 (481 to 583) | 1,658 (1,455 to 1,975) | 2,289 (1,958 to 2,758) |
| Kept `Hmac`, 256 bytes | 1,102 (1,023 to 1,140) | 4,182 (3,698 to 5,191) | 6,266 (5,882 to 8,200) |
| Kept `Hmac`, 1,024 bytes | 2,628 (2,605 to 2,772) | 14,296 (13,449 to 16,273) | 19,571 (17,869 to 23,308) |
| Kept `Hmac`, 16,384 bytes | 33,993 (33,744 to 34,234) | 194,349 (183,446 to 215,103) | 291,228 (255,149 to 308,439) |
| `pbkdf2`, one iteration | 424 (420 to 454) | 1,506 (1,340 to 1,718) | 2,650 (2,498 to 2,945) |
| Two compressions within a long message | 280 (276 to 288) | 1,323 (1,246 to 1,480) | 1,863 (1,599 to 2,306) |

### Nanoseconds

Processor time in the same form. The clock rate changed between rows and the last row
holds the time to fill its long message, so compare rows by their instructions or cycles.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 264 (256 to 288) | 1,110 (951 to 1,286) | 1,196 (881 to 1,253) |
| `hmac`, 256 bytes | 434 (424 to 450) | 1,904 (1,853 to 2,204) | 2,110 (1,437 to 2,897) |
| `hmac`, 1,024 bytes | 1,000 (918 to 1,010) | 4,684 (4,285 to 6,628) | 7,535 (6,327 to 8,697) |
| `hmac`, 16,384 bytes | 11,605 (11,475 to 11,885) | 63,130 (55,965 to 74,545) | 91,750 (66,775 to 96,205) |
| Kept `Hmac`, 32 bytes | 182 (164 to 195) | 564 (475 to 656) | 730 (658 to 917) |
| Kept `Hmac`, 256 bytes | 358 (350 to 379) | 1,405 (1,207 to 1,768) | 2,309 (1,989 to 2,846) |
| Kept `Hmac`, 1,024 bytes | 888 (860 to 954) | 4,945 (4,498 to 5,518) | 6,623 (6,022 to 7,883) |
| Kept `Hmac`, 16,384 bytes | 11,385 (11,015 to 11,940) | 63,735 (60,580 to 72,015) | 99,040 (85,615 to 105,140) |
| `pbkdf2`, one iteration | 140 (137 to 144) | 505 (445 to 665) | 906 (829 to 1,014) |
| Two compressions within a long message | 149 (126 to 171) | 383 (307 to 481) | 493 (285 to 817) |

With the SHA extensions 5000 iterations for 32 bytes take 750.2 µs in the benchmark of the
crate, the median of 25 samples.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3,
rustc 1.103.0-nightly (47a8f579a) and Cargo 1.103.0-nightly (27b02cce6), one thread.
The source is revision `134eabb2024d51ad85c1aec86ce3d0fbe4e9b3dc` with its `Cargo.lock`.
Other work loaded the machine heavily, with a load average of 28 to 37, so times on an
idle machine are lower. The native build is release for
`RUSTFLAGS='-C target-cpu=x86-64'`, and the portable column is the same build without
`std`. The counts are those of
`perf stat -e instructions:u,cycles:u,task-clock:u`. The WebAssembly column is for
`wasm32-unknown-unknown` without vector instructions, built without the `RUSTFLAGS` of
the native build, which would leave out the bulk memory instructions of the target. It
ran in the Node.js that reports
`v27.0.0-alpha.0.5.0`, with the flags `--single-threaded --no-liftoff
--no-wasm-tier-up --no-wasm-dynamic-tiering`. Each run had a memory limit of 4 GiB.

The measuring program is a crate of its own that depends on this one and on
`thin-rust-sha2` by path. It calls this function with the kind of work, the length of
the message and the number of calls or iterations. The WebAssembly module exports it:

```rust
use std::hint::black_box;
use thin_rust_hmac::{Hmac, hmac, pbkdf2};
use thin_rust_sha2::Sha256;

static MESSAGE: [u8; 16384] = [5; 16384];

#[unsafe(no_mangle)]
pub extern "C" fn run(work: u32, len: u32, n: u32) -> u32 {
    let message = &MESSAGE[..len as usize];
    let key = black_box([7u8; 32]);
    let mut kept = 0;
    match work {
        0 => (0..n).for_each(|_| kept ^= hmac(black_box(&key), black_box(message))[0]),
        1 => {
            let mut state = Hmac::new(&key);
            for _ in 0..n {
                state.update(black_box(message));
                kept ^= state.finalize_reset()[0];
            }
        }
        2 => {
            let mut out = [0; 32];
            pbkdf2(&key, &[1; 16], n, &mut out).unwrap();
            kept = out[0];
        }
        _ => {
            let mut hasher = Sha256::new();
            hasher.update(&vec![5; n as usize * 128]);
            kept = hasher.finalize()[0];
        }
    }
    u32::from(kept)
}
```

The benchmark of the crate times the native operations:

```sh
RUSTFLAGS='-C target-cpu=x86-64' make bench CRATE=thin-rust-hmac
```

## Minimum memory

- No operation allocates. `tests/allocations.rs` holds the count at zero.
- An `Hmac` takes 360 bytes on x86-64, three hash states of 120. `pbkdf2` holds eight
  hash states at most, whatever the length of the output.
- Each call uses at least 3 KiB of stack, which it overwrites at its end, and 32 KiB in a
  build with debug assertions.
- The outputs of `pbkdf2`, `hkdf` and `hkdf_expand` are written into the caller's slice
  block by block.

## Trade-offs

- Every copied state, digest and block is overwritten after use, in each iteration of
  PBKDF2 as well. That is part of the cost beside the compressions.
- The stack that a call used is overwritten once at its end. With the SHA extensions this
  takes about 95 of the 1,478 instructions of `hmac` for 32 bytes and 110 in a whole call
  of `pbkdf2`, whatever the iteration count. For a message under a kept `Hmac` it takes
  about 230 of 987, in two calls.
- The iterations of one block follow each other, and the blocks of an output are
  derived one after the other on one thread.
- An iteration count that suits a device with SHA-256 instructions takes about six
  times as long in WebAssembly. Choose it on the slowest device.
