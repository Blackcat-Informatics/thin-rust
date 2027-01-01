<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Contributing to thin-rust

Read the [goals](GOALS.md) and [code of conduct](CODE_OF_CONDUCT.md).
Use the [private channel](SECURITY.md) for security concerns.

## Describe the behavior

Search [existing issues](https://github.com/Blackcat-Informatics/thin-rust/issues).
Give the smallest original input that shows the problem, the expected and
observed result, the crate version or commit, target and toolchain. For a
performance change, describe the workload and report time and memory under
the same conditions.

## Establish the origin

Apply the [origin rule](GOALS.md#verified-origin) to every contribution.
Source that Blackcat Informatics wrote moves here by the
[move procedure](PLAN.md#move-code-with-a-verified-origin) and leaves its
donor repository. A part with a doubtful origin is written anew by the
[rewrite procedure](PLAN.md#rewrite-code-with-a-doubtful-origin). If you
have seen the doubtful implementation, help specify the behavior or verify
the result. Document [origin and rights](PROVENANCE.md#library-contributions).
Keep source and tests of outside projects out of contributions and issue
reports.

Create a branch from `main` for a focused change. Add a library alongside
its first working operation. Inherit the [workspace settings](Cargo.toml),
declare internal dependencies once and explain the need for each edge.
Keep host resources under caller control. Test the boundaries, failure
paths and results on native hosts and WebAssembly.

## Add a library

Start from the contract, including its original acceptance cases.
The initial contracts cover [errors](docs/contracts/error.md) and
[arguments](docs/contracts/args.md). Include the [inventory](docs/releases.md#prepare-the-package)
with the first contribution and update the digests for every changed file.

Write `OPTIMIZATIONS.md` at the crate root with the sections that the
[optimization guide](docs/HOW_TO_OPTIMIZE.md#crate-guides) names, and link
it once in that guide's table. Add one entry for the crate to the
[guide to uses](docs/THIN-RUST-FOR-FUN-AND-PROFIT.md#crates). Follow
the optimization guide to refresh the [crate index](docs/capabilities.md)
when adding a crate.

Give each library a public caller in `examples/<crate>-portable.rs`.
Exercise a successful operation and a refusal with explicit assertions
that remain enabled in release builds. Return success only after both
pass. A crate with no typed refusal, such as a development tool, asserts
a second observable result in its place. Avoid process arguments, output streams and host imports. The
same example runs on a native host and as a freestanding WebAssembly
executable. The Node.js runner calls the exported `main` and fails on
missing imports, traps and nonzero status.

Give a crate that reads untrusted input a [fuzz target](docs/fuzzing.md) and a
corpus test with the same checks. Name every crate in that guide.

Keep the library free of unsafe code. The one exception is code that the
[kernel rule](GOALS.md#maximal-performance) allows. Name the
kernel module in `KERNELS` in the [policy check](tools/check.py), with the
condition of the targets on which it holds unsafe code. The module may hold
unsafe blocks, unsafe implementations and declarations of platform functions,
each with its proof, and unsafe functions with their contract. The policy check
then checks the crate against that rule and runs its portable example in
a WebAssembly build with vector instructions as well.

For `thin-rust-args`, exercise the Windows cases in
`tests/windows_paths.rs`. CI runs that target on Windows for a pull request
that changes a crate with code of its own for Windows, and on `main`. A crate with
code for macOS runs its tests in the job `macos` in the same way. Follow the [measurement guide](docs/measurements.md)
for benchmarks and the [compatibility policy](docs/compatibility.md)
for version changes.

## Check and submit

Follow the [build instructions](README.md#build-and-run-the-gates).
Use `cargo test --locked -p <crate> <test>` for a focused Rust test.
Run `make precommit` through the tracked hook. Run `make check test` and
build the book when changing documentation.

Use a short descriptive commit subject. Explain the behavior, compatibility
impact, dependency costs and provenance in the pull request. Link related
issues there. List the checks run and any outstanding verification.

## Contributor License Agreement

Contributions are accepted under the Blackcat Informatics® Inc. Individual
Contributor License Agreement:
https://gist.github.com/paudley/9dc0e45e79ad668b4c74b6c55a93e710

CLA Assistant asks for your signature on your first pull request. One
signature covers every Blackcat Informatics® repository that refers to it.

Contributors are responsible for the provenance and licensing of everything
they submit, regardless of the tools, methods or assistance used in its
creation.
