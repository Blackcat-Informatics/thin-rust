<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Repository guidelines

Read the [goals](GOALS.md), [implementation plan](PLAN.md) and
[contribution guide](CONTRIBUTING.md) before changing thin-rust.
`.goals` links to the goals. The [README](README.md) defines the project
terms, tool versions and check commands.

## Independent libraries

- Follow the [clean-room procedure](PLAN.md#separate-specification-from-implementation)
  for every implementation. Keep reference source, patches, test bodies
  and separately licensed data out of the implementation context.
- Add a crate under `crates/` with its first working operation and caller.
  Inherit package metadata and lints. Declare versions for internal
  dependencies once in `[workspace.dependencies]`.
- Preserve Rust 1.98 compatibility and support `wasm32-unknown-unknown`.
  Keep host resources explicit, return typed errors and test resource
  boundaries. Explain unsafe boundaries and the evidence for any change
  to the workspace safety policy.
- Follow the [license terms](LICENSING.md) and maintain
  [provenance](PROVENANCE.md). The [release guide](docs/releases.md)
  governs artifact checks and publication.
- Start from the [error](docs/contracts/error.md) and
  [argument](docs/contracts/args.md) contracts. Apply the
  [compatibility policy](docs/compatibility.md) and
  [measurement convention](docs/measurements.md).

## Repository work

Keep the documentation current. Add public guide chapters to
[the book builder](tools/book.py). Keep work status in the forge.
Follow the [brand guide](docs/BRAND.md) when preparing public materials.

Use the narrowest check that exercises the affected behavior. Run
`make precommit` through the tracked hook. Use `make check test` for
the full repository gates. Keep checks and their tests together in
`tools/`. Describe the change, impact and verification in the pull request.
