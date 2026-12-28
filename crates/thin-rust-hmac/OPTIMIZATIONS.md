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
  32 bytes that takes about half the instructions of `hmac`. Each move of the value can
  leave a copy of its keyed states on the stack, which `hmac` does not.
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
0.2 percent.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 1,368 | 16,505 | 20,784 |
| `hmac`, 256 bytes | 2,027 | 32,301 | 39,482 |
| `hmac`, 1,024 bytes | 3,887 | 79,437 | 95,417 |
| `hmac`, 16,384 bytes | 41,087 | 1,022,157 | 1,214,031 |
| Cloned `Hmac`, 32 bytes | 743 | 8,379 | 10,510 |
| Cloned `Hmac`, 256 bytes | 1,402 | 24,175 | 29,215 |
| Cloned `Hmac`, 1,024 bytes | 3,262 | 71,311 | 85,145 |
| Cloned `Hmac`, 16,384 bytes | 40,462 | 1,014,031 | 1,203,796 |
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
| `hmac`, 32 bytes | 733 (727 to 754) | 3,753 (2,902 to 4,219) | 4,719 (4,237 to 5,444) |
| `hmac`, 256 bytes | 1,223 (1,189 to 1,338) | 6,353 (5,968 to 7,930) | 9,148 (8,302 to 9,771) |
| `hmac`, 1,024 bytes | 2,808 (2,752 to 2,848) | 15,214 (13,485 to 16,142) | 23,042 (20,304 to 26,960) |
| `hmac`, 16,384 bytes | 34,055 (33,992 to 34,211) | 200,084 (171,200 to 214,940) | 278,997 (239,189 to 313,178) |
| Cloned `Hmac`, 32 bytes | 469 (461 to 489) | 1,735 (1,531 to 2,085) | 2,653 (2,370 to 2,920) |
| Cloned `Hmac`, 256 bytes | 1,003 (985 to 1,095) | 4,608 (4,008 to 5,243) | 6,343 (5,907 to 7,084) |
| Cloned `Hmac`, 1,024 bytes | 2,652 (2,613 to 2,677) | 15,158 (14,483 to 16,933) | 20,708 (18,852 to 21,663) |
| Cloned `Hmac`, 16,384 bytes | 33,918 (33,795 to 34,093) | 180,767 (169,048 to 212,503) | 280,109 (253,327 to 289,884) |
| `pbkdf2`, one iteration | 425 (410 to 443) | 1,532 (1,249 to 1,846) | 2,461 (2,144 to 2,776) |
| Two compressions within a long message | 283 (279 to 286) | 1,399 (1,131 to 1,447) | 1,794 (1,293 to 2,464) |

### Nanoseconds

Processor time in the same form. The clock rate changed between rows and the last row
holds the time to fill its long message, so compare rows by their instructions or cycles.

| Work | SHA extensions | Portable | WebAssembly |
| --- | ---: | ---: | ---: |
| `hmac`, 32 bytes | 251 (237 to 256) | 1,294 (917 to 1,468) | 1,622 (1,367 to 1,911) |
| `hmac`, 256 bytes | 423 (399 to 443) | 1,556 (1,403 to 1,838) | 3,184 (2,844 to 3,376) |
| `hmac`, 1,024 bytes | 960 (928 to 985) | 3,763 (3,490 to 3,826) | 7,902 (6,954 to 9,334) |
| `hmac`, 16,384 bytes | 11,550 (11,330 to 11,665) | 48,860 (38,380 to 54,870) | 95,855 (79,485 to 106,680) |
| Cloned `Hmac`, 32 bytes | 161 (154 to 166) | 389 (380 to 523) | 743 (600 to 908) |
| Cloned `Hmac`, 256 bytes | 343 (328 to 370) | 1,479 (901 to 1,590) | 1,784 (1,163 to 2,351) |
| Cloned `Hmac`, 1,024 bytes | 902 (878 to 916) | 5,175 (4,922 to 5,749) | 4,783 (4,681 to 5,774) |
| Cloned `Hmac`, 16,384 bytes | 11,560 (11,300 to 11,760) | 60,945 (57,260 to 72,130) | 82,615 (53,315 to 96,470) |
| `pbkdf2`, one iteration | 138 (136 to 151) | 521 (415 to 625) | 576 (447 to 751) |
| Two compressions within a long message | 134 (123 to 140) | 495 (438 to 517) | 542 (384 to 861) |

With the SHA extensions 5000 iterations for 32 bytes take 636.2 µs in the benchmark of the
crate, the median of 25 samples.

### Machine and command

The machine is an AMD Ryzen AI Max+ 395 with 32 threads and 93 GiB of memory, Linux 7.3,
rustc 1.103.0-nightly (47a8f579a) and Cargo 1.103.0-nightly (27b02cce6), one thread.
The source is revision `d66fa1a5bebac461afecc9997665f1e9939a19ad` with its `Cargo.lock`.
Other work loaded the machine heavily, with a load average of 38 to 52, so times on an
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
- The output of `pbkdf2` is written into the caller's slice block by block.

## Trade-offs

- Every copied state, digest and block is overwritten after use, in each iteration of
  PBKDF2 as well. That is part of the cost beside the compressions.
- The iterations of one block follow each other, and the blocks of an output are
  derived one after the other on one thread.
- An iteration count that suits a device with SHA-256 instructions takes about six times
  as long in WebAssembly. Choose it on the slowest device.
