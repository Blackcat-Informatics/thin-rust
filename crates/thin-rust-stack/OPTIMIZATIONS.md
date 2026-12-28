<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-stack`

The crate is a guard. What matters is that a check costs little at each level of a
recursion, and that a thread learns its floor once. See the [README](README.md) for the
items.

## Automatic

- A check is one load of a thread-local, one subtraction and one comparison: about 18
  instructions for each level of the recursion measured below.
- The floor is read from the operating system at the first check of a thread and then kept.
  A read that fails is not kept, and the next check asks again.
- A thread that `on_stack` starts reads its floor once, before the closure runs, where the
  crate has a platform call. The read finds what the C library keeps inside the request.
- A budget of levels leaves the check as it is. The level past the budget installs a floor
  that leaves nothing, and the check meets it by the same comparison.

## Opt-in

- `on_stack` and `on_stack_scoped` give a deep pass a stack of its own size. Run one around
  the whole pass, since each call starts a thread natively.
- `reserve` keeps stack for a recursion of known depth that makes no checks. It moves the
  floor, so the checks cost what they did.
- `walk` with `walk_is_low` guards a recursion without a way to return an error.
- `Context::on_depth` with `level` bounds a recursion by a count.

## Maximum throughput

The machine is an AMD Ryzen AI MAX+ 395 with 93 GiB of memory under Linux 7.3.8 and the GNU
C library 2.44. The compiler is `rustc 1.103.0-nightly (47a8f579a 2026-12-20)` with LLVM
23.1.8 and `cargo 1.103.0-nightly (27b02cce6 2026-12-18)`, with
`cargo build --release`, `opt-level = 3` and `target-cpu=native`. The machine carried other
work, with a load average of 51 to 63 on its 32 hardware threads, so the times are higher
and spread wider than on a quiet one. The instruction counts do not depend on the load.

The measured source is that of revision `478d5d2589044db0c632c63945d2fe98549454bf`. The
measuring programs stand outside the workspace and have a lockfile of their own, which holds
this crate and `thin-rust-error` by path. The comparison with the donor adds the donor's
crate by path and `libc` 0.2.192, which the donor uses.

One program calls the public interface in each form. Fifteen rounds ran the forms in turn,
each under `systemd-run --user --scope -p MemoryMax=4G -p MemorySwapMax=0` and
`perf stat -e instructions:u,cycles:u`. A count is the difference between two runs, one with
twice the operations of the other. A time is that of the longer run, divided by its
operations. Each figure is a median, with the second lowest and the second highest value in
brackets. The instructions are those in user mode. The work of the kernel shows in the times
alone.

### The platform call against a new thread

This is what the unsafe code of the crate saves. A thread that the crate did not start can
learn its floor by one platform call. Without that call it can only move the recursion to a
thread whose stack size it states.

| One operation | Time in nanoseconds | Instructions |
| --- | ---: | ---: |
| First check of a started thread, with the platform call | 254 (199 to 396) | 590 |
| First check of the main thread, with the platform call | 31,071 (25,124 to 34,621) | 76,323 (74,834 to 78,332) |
| The same check on a new thread of `on_stack` | 108,899 (71,106 to 247,384) | 7,649 (7,649 to 7,649) |

On a started thread the call takes about a four-hundredth of the time. On the main thread
the GNU C library reads the memory map of the process, which takes over a quarter of the time of
a new thread here and grows with the number of mappings. Each thread pays for the call once.
A new thread is due for every recursion that a caller moves, and its closure sees none of
the thread-local values of the caller. The call stays for these reasons.

### A check in each level

A recursion of 1,000 levels does nothing but call itself. The second form calls
`check_margin` in each level. The third opens a `level` as well.

| Form | Time in nanoseconds | Instructions | Instructions for each level |
| --- | ---: | ---: | ---: |
| No check | 3,587 (3,301 to 3,898) | 10,013 | 10 |
| `check_margin` | 3,829 (3,602 to 4,082) | 28,013 | 28 |
| `level` and `check_margin` | 7,108 (5,797 to 7,464) | 65,052 | 65 |

A check adds 18 instructions to a level, whose time stays within the spread here. An open
level adds 37 more, about 3.3 nanoseconds.

### The donor's crate against this one

The donor is `purrdf-stack` of PurRDF at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`. One program holds both crates and calls the same
operation of each in turn, 15 rounds in alternating order, on a started thread. A count is
again the difference between two runs.

| One operation | Donor, nanoseconds | Here, nanoseconds | Donor, instructions | Here, instructions |
| --- | ---: | ---: | ---: | ---: |
| 1,000 levels with `check_margin` | 4,925 (3,054 to 10,180) | 4,113 (2,996 to 15,789) | 28,010 | 28,010 |
| Two calls of `replace_context`, there and back | 18.5 (16.9 to 20.8) | 11.0 (9.8 to 12.6) | 75 | 44 |
| First check, with the platform call | 245 (199 to 376) | 243 (218 to 334) | 612 | 606 |
| `walk` around one `walk_is_low` | 14.3 (13.8 to 17.5) | 14.4 (13.2 to 18.9) | 73 | 73 |
| `reserve` and its drop | 8.3 (7.5 to 11.5) | 8.0 (7.1 to 10.3) | 91 | 86 |
| `on_stack` around one check | 76,599 (57,494 to 133,078) | 80,596 (66,098 to 246,100) | 7,646 (7,625 to 7,688) | 7,643 (7,622 to 7,684) |

No operation takes more instructions than in the donor. The times of all but the switch of
contexts lie within each other's spread. The switch is faster because the state beside the
floor is one block, although a context here also holds a budget of levels.

### WebAssembly

The same program for `wasm32-unknown-unknown` ran in Node.js `v27.0.0-alpha.0.5.0` under the
same memory limit: 15 rounds after 3 that were not counted. The figures are nanoseconds.
Counts of instructions are not available there.

| One operation | Time |
| --- | ---: |
| First check, which takes the default floor | 3.3 (3.1 to 3.4) |
| `on_stack` around one check, inline | 29.0 (26.7 to 31.3) |
| 1,000 levels, no check | 2,310 (2,152 to 2,510) |
| 1,000 levels, `check_margin` | 3,207 (3,128 to 3,470) |
| 1,000 levels, `level` and `check_margin` | 11,117 (10,420 to 11,603) |

`make bench CRATE=thin-rust-stack` times the same operations on another machine.

## Minimum memory

- The state of the crate is a floor and one small block for each thread. Nothing but `on_stack` allocates,
  and it makes the allocations of one thread start in the standard library.
- The margin is held back from every guarded recursion: 128 KiB natively and 64 KiB on
  `wasm32`.
- A thread takes address space for its whole stack and memory for the pages that it
  touches. Ask `on_stack` for what the pass needs.

## Trade-offs

- Check once in each level, and not for each piece of work inside it. The frames between
  two checks must fit in the margin.
- A larger stack admits deeper input and takes more address space. A smaller one refuses
  earlier.
- Open a `level` only where a budget serves: on a system whose floor the crate cannot read,
  or in WebAssembly for frames that hold nothing in memory. It costs about twice what the
  check does.
- Where the floor is unknown and no budget is set, every check refuses. The guard never
  switches itself off.
