<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-hmac`

The cost is that of the compressions of SHA-256. A short message under a new key takes
four, under a key already taken in two, and one iteration of PBKDF2 takes two. See the
[README](README.md) for the functions.

## Automatic

- With `std` the hash runs on the SHA-256 instructions of the processor where it has
  them, found at run time by `thin-rust-sha2`.
- `pbkdf2` takes in the password once. It keeps the two hash states behind the padded
  key and copies them for each iteration, which saves two of four compressions.
- The salt is taken in once, however many blocks the output has.
- Whole blocks of a message are read where they lie.

## Opt-in

- Keep an `Hmac` that has the key and no message, and clone it for each message. At
  32 bytes that takes about half the instructions of `hmac` on the portable path and 71
  percent of them with the SHA extensions. A move of the value by the caller can leave a
  copy of its keyed states in memory, which `hmac` does not.
- Pass a message to `update` in long parts. Each call of `new`, `clone`, `update` and
  `finalize` overwrites 2 KiB of the stack, which takes about 100 instructions.
- Ask `pbkdf2` for at most 32 bytes. Each further block repeats all iterations, and an
  opponent who can test a guess on the first block does not pay for the others. Where
  more key material is needed, derive it from those 32 bytes with `hmac` and a
  different label for each key.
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
2.5 percent.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 1,457 | 16,596 | 20,939 |
| `hmac`, 256 bytes | 2,116 | 32,392 | 39,643 |
| `hmac`, 1,024 bytes | 3,976 | 79,521 | 95,572 |
| `hmac`, 16,384 bytes | 41,176 | 1,022,248 | 1,214,290 |
| Cloned `Hmac`, 32 bytes | 1,038 | 8,674 | 10,940 |
| Cloned `Hmac`, 256 bytes | 1,697 | 24,470 | 29,639 |
| Cloned `Hmac`, 1,024 bytes | 3,557 | 71,606 | 85,582 |
| Cloned `Hmac`, 16,384 bytes | 40,715 | 1,014,326 | 1,204,282 |
| `pbkdf2`, one iteration | 673 | 8,310 | 10,529 |
| Two compressions within a long message | 314 | 7,860 | 9,325 |

On the portable path an iteration takes 6 percent more instructions than two
compressions within a long message. With the SHA extensions, where the compressions are
short, the copies, the padding and the overwriting come to 53 percent of the
instructions.

### Cycles

User-mode cycles, with the second lowest and the second highest of the nine in
brackets.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 818 (797 to 876) | 3,933 (3,383 to 4,390) | 4,327 (4,224 to 4,662) |
| `hmac`, 256 bytes | 1,305 (1,264 to 1,353) | 7,833 (6,881 to 8,640) | 7,940 (7,284 to 9,599) |
| `hmac`, 1,024 bytes | 2,923 (2,860 to 3,017) | 17,333 (14,157 to 19,481) | 19,432 (18,634 to 22,505) |
| `hmac`, 16,384 bytes | 34,158 (34,071 to 34,282) | 184,206 (156,245 to 203,299) | 243,637 (224,946 to 256,346) |
| Cloned `Hmac`, 32 bytes | 625 (596 to 707) | 1,728 (1,552 to 2,174) | 2,494 (2,000 to 2,739) |
| Cloned `Hmac`, 256 bytes | 1,229 (1,155 to 1,276) | 4,252 (4,138 to 5,759) | 6,274 (5,617 to 7,579) |
| Cloned `Hmac`, 1,024 bytes | 2,725 (2,585 to 2,824) | 14,510 (13,107 to 17,216) | 17,290 (16,293 to 18,039) |
| Cloned `Hmac`, 16,384 bytes | 33,956 (33,678 to 34,089) | 224,049 (206,978 to 231,055) | 263,271 (251,356 to 287,939) |
| `pbkdf2`, one iteration | 440 (423 to 443) | 1,771 (1,433 to 2,093) | 2,097 (2,048 to 2,975) |
| Two compressions within a long message | 288 (280 to 340) | 1,334 (1,195 to 1,360) | 1,893 (1,570 to 2,341) |

### Nanoseconds

Processor time in the same form. The clock rate changed between rows and the last row
holds the time to fill its long message, so compare rows by their instructions or cycles.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 280 (265 to 302) | 1,001 (776 to 1,174) | 1,432 (1,397 to 1,608) |
| `hmac`, 256 bytes | 448 (427 to 475) | 2,079 (1,812 to 2,664) | 3,017 (2,229 to 3,840) |
| `hmac`, 1,024 bytes | 998 (943 to 1,046) | 5,183 (4,166 to 6,256) | 7,034 (5,959 to 7,703) |
| `hmac`, 16,384 bytes | 11,460 (11,315 to 11,775) | 61,970 (52,725 to 69,120) | 61,410 (58,665 to 86,265) |
| Cloned `Hmac`, 32 bytes | 210 (201 to 246) | 583 (538 to 748) | 650 (550 to 915) |
| Cloned `Hmac`, 256 bytes | 416 (373 to 438) | 1,436 (1,391 to 1,949) | 1,712 (1,537 to 2,047) |
| Cloned `Hmac`, 1,024 bytes | 912 (886 to 1,000) | 4,948 (4,444 to 5,802) | 5,861 (5,496 to 7,855) |
| Cloned `Hmac`, 16,384 bytes | 11,230 (10,695 to 11,535) | 74,505 (69,945 to 78,015) | 87,570 (77,990 to 100,095) |
| `pbkdf2`, one iteration | 148 (137 to 154) | 589 (464 to 721) | 969 (722 to 1,049) |
| Two compressions within a long message | 126 (119 to 136) | 491 (422 to 509) | 701 (546 to 878) |

With the SHA extensions 5000 iterations for 32 bytes take 715.3 µs in the benchmark of the
crate, the median of 25 samples.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3,
rustc 1.103.0-nightly (47a8f579a) and Cargo 1.103.0-nightly (27b02cce6), one thread.
The source is revision `e2c6c2392fade0bf78b26c43368c559b62574ee9` with its `Cargo.lock`.
Other work loaded the machine heavily, with a load average of 24 to 37, so times on an
idle machine are lower. The native build is release for
`RUSTFLAGS='-C target-cpu=x86-64'`, and the portable column is the same build without
`std`. The counts are those of
`perf stat -e instructions:u,cycles:u,task-clock:u`. The WebAssembly column is for
`wasm32-unknown-unknown` without vector instructions, in the Node.js that reports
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
            let keyed = Hmac::new(&key);
            for _ in 0..n {
                let mut state = black_box(&keyed).clone();
                state.update(black_box(message));
                kept ^= state.finalize()[0];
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
- An `Hmac` takes 240 bytes on x86-64. `pbkdf2` holds four of them at most, whatever
  the length of the output.
- Each call uses at least 2 KiB of stack, which it overwrites at its end, and 32 KiB in a
  build with debug assertions.
- The output of `pbkdf2` is written into the caller's slice block by block.

## Trade-offs

- Every copied state, digest and block is overwritten after use, in each iteration of
  PBKDF2 as well. That is part of the cost beside the compressions.
- The stack that a call used is overwritten once at its end. With the SHA extensions this
  takes 90 of the 1,457 instructions of `hmac` for 32 bytes and 73 in a whole call of
  `pbkdf2`, whatever the iteration count. For a cloned `Hmac` it takes 296 of 1,038, in
  three calls.
- The iterations of one block follow each other, and the blocks of an output are
  derived one after the other on one thread.
- An iteration count that suits a device with SHA-256 instructions takes five to seven
  times as long in WebAssembly. Choose it on the slowest device.
