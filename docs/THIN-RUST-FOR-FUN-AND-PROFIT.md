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

## Crates

An entry uses the package name in code formatting as its heading and
states, in order: **What it is**, **Why use it**, **Where it came from**,
**Alternative uses**, **Pairs with** and **Performance page**. Alternative
uses name the public items a use relies on and what the caller supplies.
State whether a listed use was compiled and run.
