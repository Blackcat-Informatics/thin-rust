<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust for fun and profit

This guide says what each thin-rust crate is for and what else it is good
for. Every crate under `crates/` has exactly one entry under
[Crates](#crates), and `make policy` fails a crate without one.

## What thin-rust is

thin-rust is a family of small Rust libraries for native hosts and
WebAssembly. Each crate does one job, depends only on the Rust toolchain
libraries and the thin-rust crates its work requires, and behaves the same
for every caller because it has no Cargo features. Files, clocks, entropy
and threads stay with the host.

The crates began inside larger projects. The interesting uses are often
the ones those projects never had: the same parser in a browser, the same
error protocol in a firmware log, the same digest in a build script.

## Choose a crate from your problem

| Your problem | Start with |
| --- | --- |
| Prove that an operation allocates nothing, or stays under a memory budget | [`thin-rust-alloc-probe`](#thin-rust-alloc-probe) |

## Crates

An entry uses the package name in code formatting as its heading and
states, in order: **What it is**, **Why use it**, **Where it came from**,
**Alternative uses**, **Pairs with** and **Performance page**. Alternative
uses name the public items a use relies on and what the caller supplies.
State whether a listed use was compiled and run.

### `thin-rust-alloc-probe`

**What it is.** A counting global allocator with a per-thread and a
whole-process measurement window. A `Measurement` reports allocation count,
requested bytes, retained bytes and peak working bytes separately.

**Why use it.** An allocation claim becomes a test assertion. The crate has
no dependency and a binary opts in by registering the allocator, so it
costs nothing where it is not used.

**Where it came from.** PurRDF's `purrdf-alloc-probe`, where it backs every
"allocates nothing" and peak-memory claim in that workspace.

**Alternative uses.** None of these was compiled or run for this guide.

- Fail a pull request that adds an allocation to a hot path: open a
  `CurrentThreadWindow` around the call in a test and assert on
  `Measurement::allocations`. The caller supplies the workload.
- Size a memory limit for a service or a WebAssembly module: run a
  representative request inside `WholeProcessWindow::metered` and read
  `peak_working_bytes`.
- Find a leak between two points of a long-running job: compare
  `retained_bytes` from two `sample` calls on one open window.
- Teach what a collection does: count the reallocations of a growing
  `Vec` with and without `with_capacity`.

**Pairs with.** Every thin-rust crate uses it as a development dependency
for its own allocation contract.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-alloc-probe/OPTIMIZATIONS.md)
