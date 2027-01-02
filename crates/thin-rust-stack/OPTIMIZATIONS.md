<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-stack`

The crate is a guard. What matters is that a check costs little at each level of a
recursion, and that a thread learns its floor once. See the [README](README.md) for the
items.

## Resources

Guard recursion by depth and stack margin. Reserve 128 KiB on native hosts and
64 KiB on WebAssembly. A depth limit also bounds calls on the engine stack.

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
- `on_stack_local` gives the pass a mapped stack on the calling thread, at about a seventh
  of the time of a thread here. It serves a pass that is not `Send` or that reads the
  thread-local values of its caller. Each call maps and releases its stack, so run one
  around the whole pass as well.
- `reserve` keeps stack for a recursion of known depth that makes no checks. It moves the
  floor, so the checks cost what they did.
- `walk` with `walk_is_low` guards a recursion without a way to return an error.
- `Context::on_depth` with `level` bounds a recursion by a count.

## Maximum throughput

The machine is an AMD Ryzen AI MAX+ 395 with 93 GiB of memory under Linux 7.3.8 and the GNU
C library 2.44. The compiler is `rustc 1.103.0-nightly (47a8f579a 2026-12-20)` with LLVM
23.1.8 and `cargo 1.103.0-nightly (27b02cce6 2026-12-18)`, with
`cargo build --release`, `opt-level = 3` and `target-cpu=native`. The machine carried other
work on its 32 hardware threads, with a load average of 38 to 45 where a table states no
other, so the times are higher and spread wider than on a quiet one. The tables at the
source of `thin-rust-stack` 0.1.3 come from programs built without `target-cpu=native`. The instruction counts do not depend on the load.

The measured source is that of revision `10fadb7dfea3bc5f4a787995edd1e1c409d758fe` where a
table states no other. The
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
| First check of a started thread, with the platform call | 240 (187 to 306) | 590 |
| First check of the main thread, with the platform call | 27,553 (23,630 to 33,164) | 76,483 (75,595 to 77,611) |
| The same check on a new thread of `on_stack` | 75,429 (47,113 to 129,037) | 8,433 (8,433 to 8,446) |

On a started thread the call takes about a three-hundredth of the time. On the main thread
the GNU C library reads the memory map of the process, which takes over a third of the time of
a new thread here and grows with the number of mappings. Each thread pays for the call once.
Without the call, a caller moves every recursion to a stack whose size it states and pays
for a thread or a mapping each time. The call stays for these reasons.

### A mapped stack against a new thread

This is what the switch of stacks saves. `on_stack_scoped` does the same task without
unsafe code for a computation that is `Send`: it starts a thread, and the computation
sees the thread-local values of that thread. Both forms ran one `is_low` on a stack of
1 MiB, 20,000 and 40,000 times in each of 15 rounds, by the method above, at the source
of `thin-rust-stack` 0.1.3 and under a load average of 22 to 33.

| One operation | Time in nanoseconds | Instructions |
| --- | ---: | ---: |
| `on_stack`, a new thread | 40,879 (25,764 to 86,004) | 8,637 |
| `on_stack_local`, a mapped stack | 5,759 (4,469 to 6,547) | 454 |

The mapped stack takes about a seventh of the time and a nineteenth of the instructions
in user mode. Its time is that of three system calls: one maps the stack, one protects
the guard page and one releases both. On `wasm32` all three forms run inline, as the
table for WebAssembly shows for `on_stack`.

### A check in each level

A recursion of 1,000 levels does nothing but call itself. The second form calls
`check_margin` in each level. The third opens a `level` as well. The source is that of
`thin-rust-stack` 0.1.3, under a load average of 17 to 26.

| Form | Time in nanoseconds | Instructions | Instructions for each level |
| --- | ---: | ---: | ---: |
| No check | 2,189 (2,156 to 2,312) | 10,011 | 10 |
| `check_margin` | 3,316 (3,280 to 3,499) | 28,011 | 28 |
| `level` and `check_margin` | 6,828 (6,688 to 7,974) | 71,059 | 71 |

A check adds 18 instructions to a level, about 1.1 nanoseconds. An open level adds 43
more, about 3.5 nanoseconds.

### The donor's crate against this one

The donor is `purrdf-stack` of PurRDF at revision
`ab0828acfe6772b35b4b2999c49739ce26f8eefe`. One program holds both crates and calls the same
operation of each in turn, 15 rounds in alternating order, on a started thread. A count is
again the difference between two runs. The source here is that of `thin-rust-stack` 0.1.3,
under a load average of 25 to 29.

| One operation | Donor, nanoseconds | Here, nanoseconds | Donor, instructions | Here, instructions |
| --- | ---: | ---: | ---: | ---: |
| 1,000 levels with `check_margin` | 3,502 (3,461 to 3,612) | 3,507 (3,473 to 3,727) | 28,011 | 28,011 |
| Two calls of `replace_context`, there and back | 32.3 (32.1 to 33.9) | 38.4 (38.2 to 39.5) | 133 | 131 |
| `walk` around one `walk_is_low` | 24.2 (24.1 to 24.7) | 23.7 (23.4 to 24.4) | 115 | 111 |
| `reserve` and its drop | 7.8 (7.7 to 9.5) | 7.2 (7.1 to 9.8) | 130 | 133 |
| `on_stack` around one check | 27,497 (25,263 to 31,859) | 27,623 (26,080 to 41,078) | 7,964 (7,922 to 7,985) | 8,805 (8,784 to 8,827) |

The first check of a thread, with the platform call, is the difference between a new
thread that makes one check and a new thread that makes none: 876 instructions in the
donor and 898 here. Its time lies within the spread of a new thread, about 27
microseconds in both.

`on_stack` takes about 840 more instructions than in the donor. The new thread reads its
real floor there, which the donor does not, and a recursion in the donor can overflow
where static thread-local values take a part of the stack. The spread of the row hides the
cost. A second program called the two in turn, 20,000 times each, in five runs: the median
of a call was 25.1 to 41.6 microseconds in the donor and 0.3 to 0.6 microseconds more
here, which is 1 to 2 percent.

A `reserve` takes 3 more instructions than in the donor, and the switch of contexts takes
2 fewer and about 6 nanoseconds more. A context here also holds a budget of levels, an
installed floor and its identity, and a guard records the identity of its context so that
it closes there alone. The times of the other operations lie within each other's spread.

### WebAssembly

The same program for `wasm32-unknown-unknown` ran in Node.js `v27.0.0-alpha.0.5.0` under the
same memory limit: 15 rounds after 3 that were not counted. The figures are nanoseconds.
Counts of instructions are not available there.

| One operation | Time |
| --- | ---: |
| First check, which takes the default floor | 2.4 (1.6 to 2.8) |
| `on_stack` around one check, inline | 21.9 (18.8 to 26.2) |
| 1,000 levels, no check | 1,663 (1,412 to 2,008) |
| 1,000 levels, `check_margin` | 2,477 (1,928 to 2,735) |
| 1,000 levels, `level` and `check_margin` | 8,788 (8,199 to 9,478) |

`make bench CRATE=thin-rust-stack` times the same operations on another machine.

## Minimum memory

- The state of the crate is a floor and one small block for each thread. Nothing but `on_stack` allocates,
  and it makes the allocations of one thread start in the standard library.
- `on_stack_local` allocates nothing on the heap. It maps the bytes asked for, rounded up
  to whole pages, and one guard page, and the system gives memory for the pages that the
  pass touches.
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
