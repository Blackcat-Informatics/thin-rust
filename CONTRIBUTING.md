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

## Preserve independence

Keep existing source and upstream tests out of contributions and issue
reports. Work from the approved requirements and public specifications.
If you have seen another implementation, help specify the behavior or
verify the result independently. Follow the
[clean-room procedure](PLAN.md#separate-specification-from-implementation)
and document [origin and rights](PROVENANCE.md#library-contributions).

Create a branch from `main` for a focused change. Add a library alongside
its first working operation. Inherit the [workspace settings](Cargo.toml),
declare internal dependencies once and explain the need for each edge.
Keep host resources under caller control. Test the boundaries, failure
paths and results on native hosts and WebAssembly.

## Add a library

Start from the approved contract, including its original acceptance cases.
The initial contracts cover [errors](docs/contracts/error.md) and
[arguments](docs/contracts/args.md). Use a separate implementation context
with only the approved inputs. Include the [inventory](docs/releases.md#prepare-the-package)
with the first contribution and update the digests for every changed file.

Give each library a public caller in `examples/<crate>-portable.rs`.
Exercise a successful operation and a refusal with explicit assertions
that remain enabled in release builds. Return success only after both
pass. Avoid process arguments, output streams and host imports. The
same example runs on a native host and as a freestanding WebAssembly
executable. The Node.js runner calls the exported `main` and fails on
missing imports, traps and nonzero status.

For `thin-rust-args`, exercise the Windows cases in
`tests/windows_paths.rs`. CI runs that target on Windows whenever the
package exists. Follow the [measurement guide](docs/measurements.md)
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
