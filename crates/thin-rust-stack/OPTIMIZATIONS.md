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
- A thread that `on_stack` starts reads nothing. Its floor follows from the request.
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
C library 2.44. The compiler is `rustc 1.103.0-nightly (47a8f579a 2026-12-20)`, with
`cargo build --release`, `opt-level = 3` and `target-cpu=native`. The machine carried other
work, with a load average of 47 to 58 on its 32 hardware threads, so the times are higher
and spread wider than on a quiet one. The instruction counts do not depend on the load.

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
| First check of a started thread, with the platform call | 271 (232 to 383) | 586 |
| First check of the main thread, with the platform call | 33,715 (26,659 to 41,329) | 77,272 (75,840 to 78,232) |
| The same check on a new thread of `on_stack` | 133,296 (64,046 to 238,638) | 7,617 (7,616 to 7,618) |

On a started thread the call takes about a five-hundredth of the time. On the main thread
the GNU C library reads the memory map of the process, which takes a quarter of the time of a
new thread here and grows with the number of mappings. Each thread pays for the call once.
A new thread is due for every recursion that a caller moves, and its closure sees none of
the thread-local values of the caller. The call stays for these reasons.

### A check in each level

A recursion of 1,000 levels does nothing but call itself. The second form calls
`check_margin` in each level. The third opens a `level` as well.

| Form | Time in nanoseconds | Instructions | Instructions for each level |
| --- | ---: | ---: | ---: |
| No check | 2,367 (2,259 to 2,482) | 10,013 | 10 |
| `check_margin` | 3,844 (3,621 to 5,500) | 28,013 | 28 |
| `level` and `check_margin` | 6,764 (6,228 to 6,999) | 62,049 | 62 |

A check adds about 1.5 nanoseconds to a level, and an open level about 2.9 more.

### WebAssembly

The same program for `wasm32-unknown-unknown` ran in Node.js `v27.0.0-alpha.0.5.0` under the
same memory limit: 15 rounds after 3 that were not counted. The figures are nanoseconds.
Counts of instructions are not available there.

| One operation | Time |
| --- | ---: |
| First check, which takes the default floor | 3.0 (2.2 to 3.6) |
| `on_stack` around one check, inline | 23.0 (19.4 to 25.9) |
| 1,000 levels, no check | 1,744 (1,571 to 2,086) |
| 1,000 levels, `check_margin` | 2,519 (2,221 to 3,042) |
| 1,000 levels, `level` and `check_margin` | 8,894 (8,417 to 10,593) |

`make bench CRATE=thin-rust-stack` times the same operations on another machine.

## Minimum memory

- The state of the crate is a few cells for each thread. Nothing but `on_stack` allocates,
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
