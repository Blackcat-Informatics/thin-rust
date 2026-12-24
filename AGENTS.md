<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Repository guidelines

Read the [goals](GOALS.md), [implementation plan](PLAN.md) and
[contribution guide](CONTRIBUTING.md) before changing thin-rust.
`.goals` links to the goals. The [README](README.md) defines the project
terms, tool versions and check commands.

## Libraries

- Apply the [origin rule](GOALS.md#verified-origin). Move source with a
  verified origin by the [move procedure](PLAN.md#move-code-with-a-verified-origin)
  and delete it from its donor. Write a part with a doubtful origin by the
  [rewrite procedure](PLAN.md#rewrite-code-with-a-doubtful-origin), with
  the doubtful source kept out of the implementation context.
- Give each crate an `OPTIMIZATIONS.md` and an entry in the
  [optimization guide](docs/HOW_TO_OPTIMIZE.md) and the
  [guide to uses](docs/THIN-RUST-FOR-FUN-AND-PROFIT.md).
- Keep one copy of each operation. Follow the [Census guide](docs/census.md)
  when a consumer adopts a crate.
- Add a crate under `crates/` with its first working operation and caller.
  Inherit package metadata and lints. Declare versions for internal
  dependencies once in `[workspace.dependencies]`.
- Preserve Rust 1.98 compatibility and support `wasm32-unknown-unknown`.
  Keep host resources explicit, return typed errors and test resource
  boundaries. A shipped library starts with `#![forbid(unsafe_code)]`.
  Only a development tool named in [the policy check](tools/check.py)
  may contain unsafe code, and only as a development dependency.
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
