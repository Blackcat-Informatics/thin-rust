<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Repository guidelines

Read the [goals](GOALS.md), [implementation plan](PLAN.md) and
[contribution guide](CONTRIBUTING.md) before changing thin-rust.
`.goals` links to the goals. The [README](README.md) defines the project
terms, tool versions and check commands.

## Libraries

Before changing Rust code, run
`cargo raf-census discovery-skills --file PATH --task "goal"` and open
relevant guidance with the printed command. Follow the
[Census guide](docs/census.md) when changing dependency inputs.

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
  dependencies once in `[workspace.dependencies]`, and inherit each one with
  `workspace = true`. A crate that needs a later addition of another raises
  that floor there. A floor is never lowered.
- Depend only on the Rust toolchain libraries and thin-rust crates in the
  normal dependencies, build dependencies and procedural macros of a crate,
  without exception. A test, a benchmark or a repository tool may use an
  outside package only once `APPROVED` in [the policy check](tools/check.py)
  names it. A coverage-guided fuzz target is the one exception that the check
  allows: its crate lives at `crates/<name>/fuzz`, sets `publish = false`,
  declares its own workspace so that it joins none, and uses only the outside
  packages that `FUZZ_APPROVED` names, which are `libfuzzer-sys` and the packages
  its lock file resolves for it. No member, library or published crate may name
  one of them. The check reads the static imports of every Python and
  JavaScript file. It cannot see a package that a script loads by a computed
  name, as with `importlib.import_module` or `createRequire`, so load none
  that way.
- Preserve Rust 1.101.0 compatibility and support `wasm32-unknown-unknown`.
  Keep host resources explicit, return typed errors and test resource
  boundaries.
- Keep unsafe code under the [kernel rule](GOALS.md#maximal-performance).
  Every target of a shipped crate starts with `#![forbid(unsafe_code)]`.
  The library root of a crate with a kernel module named in
  [the policy check](tools/check.py) starts with `#![deny(unsafe_code)]`
  and expects unsafe code on that module alone. A development tool named
  there may contain unsafe code and is only a development dependency.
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
