<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

<p align="center">
  <a href="./docs/social-preview.png">
    <img src="./docs/thin-rust-logo.svg" width="160" height="160" alt="Black cat holding a slice of thin-crust pepperoni pizza">
  </a>
</p>

<h1 align="center">thin-rust</h1>

Small, independent Rust libraries for native hosts and WebAssembly. A
caller should be able to choose one operation, see exactly what it costs
and use it without bringing in an unrelated runtime or license.

Use the [crate index](docs/capabilities.md) to compare memory limits,
portable examples, dependencies and verified release sizes. Follow the
[record pipeline](docs/composition.md) to decode gzip into CSV, hash
framed fields and report a bounded diagnostic. The [goals](GOALS.md)
define the design and origin rule. The [plan](PLAN.md) describes how to
qualify each library with PurRDF, EntailKit, Isotrip, GMEOW and
independent users.

Start with the contracts for [borrowed error inspection](docs/contracts/error.md)
and [argument parsing](docs/contracts/args.md). They define the inputs,
observable results and acceptance cases for the first two libraries.
The [time contract](docs/contracts/time.md) states which date and time
forms `thin-rust-time` reads and which a format adapter completes.
The [compatibility policy](docs/compatibility.md) and
[measurement guide](docs/measurements.md) apply to each crate separately.

## Build and run the gates

Install GNU Make, Git, Python 3.11 or later and Rust through rustup.
Install Node.js 24 or later to execute WebAssembly examples.
The [workspace](Cargo.toml) targets **Rust 1.101.0** and edition 2024.
The [development toolchain](rust-toolchain.toml) selects nightly for
formatting and lint checks. Use stable language features. The
[Rust workflow](.github/workflows/rust.yml) also checks the minimum compiler.

Install the Rust checks and enable the tracked commit hook once per clone.
The hook needs `text-check` and `prose-check` on the local path.

```sh
cargo install cargo-deny --locked --version '=0.20.2'
cargo install cargo-raf-census --locked --version '=0.12.0'
git config core.hooksPath .githooks
```

| Command | Scope |
| --- | --- |
| `make policy` | Test release safeguards, check licenses, contribution records and workspace dependencies, and assemble the guide |
| `make precommit` | Check staged prose, repository policy and Census |
| `make census` | Check public provider paths, the dependency snapshot, duplicate bodies and donor retirements |
| `make census-shrink` | Lower the Census debt record after removing a duplicate, then check |
| `make deps-refresh` | Refresh the [dependency snapshot](docs/census.md#dependency-checks) after a change to Cargo inputs |
| `make deps-scan` | Review replacement suggestions from the workspace providers |
| `make census-embedded` | Report matching regions inside functions for review |
| `make skills` | Install or refresh the approved discovery skill on Linux |
| `make clippy` | Lint the library and binary targets on their own |
| `make clippy-all` | Lint every target, and the test support with its `regex` feature |
| `make portable test` | Run portable CI checks, including both Clippy targets, native and WebAssembly examples, and release tests |
| `make examples` | Run the record pipeline on native and WebAssembly targets |
| `make wasm` | Check libraries for WebAssembly, run the same examples on the host and in Node.js, and run the suites of `thin-rust-testkit` in Node.js |
| `make bench CRATE=<package>` | Run a single package's opt-in performance baseline |
| `make check test` | Include the local prose checks |
| `make build` | Build the release libraries |
| `make book` | Render this guide in `site/book` with mdBook 0.5.3 |

Each library lives under `crates/` and has its own version.

The [Rust workflow](.github/workflows/rust.yml) first reads the changed paths
and starts only the jobs that they need. [The plan](tools/plan.py) states the
groups of paths.

| Change | Jobs |
| --- | --- |
| Documents and provenance inventories alone, except the executable pipeline | The policy, inventory and link checks, with no build |
| Any other file | The Linux checks and the minimum compiler |
| A crate that the Arm job tests: each crate with a kernel module and `thin-rust-block` | The Arm tests and measurements as well |
| A crate with code of its own for Windows | The Windows tests as well |
| The Rust workflow, the workspace manifest, the lock file, the toolchain file, or a push to `main` that changes more than documents | Every platform |

A release runs every platform. The job `check` reports on every run and is the
one that a pull request needs. It passes when each job succeeded or was left
out by the plan.

The [Docs workflow](.github/workflows/docs.yml) builds the guide for pull
requests and pushes to `main` that change its sources. To deploy from `main`,
select GitHub Actions as the Pages source and set the repository variable
`PAGES_ENABLED` to `true`. The next push that changes the guide deploys it. The [release guide](docs/releases.md) covers package qualification,
manual publication and verification.

## Part in coordinated work

thin-rust supplies the base crates that other Blackcat Informatics projects
build on. It depends on none of them. A consumer takes a crate from crates.io
by version, and its own Census check refuses a second copy of a thin-rust
body. A change that a consumer must follow is released here first, and the
consumer adopts the new version through its own release procedure.

## House rule exceptions

Two house rules cannot hold here. The table records the one that the rule
check reads from this file. The other is the console rule, R-13. The console
is `sparrow-client`, an outside package, and a shipped crate takes none, so
the five programs of `thin-rust-testkit` write their results to standard
output themselves.

| Rule | Reason | Removed when |
| --- | --- | --- |
| R-12 | `raf-census` and `raf-workplan` depend on thin-rust crates, so a development dependency on them puts registry copies of those crates beside the workspace ones in `Cargo.lock`. The exact release is pinned in `tools/census.py` and installed as a binary | The Census libraries can be taken without a second copy of a thin-rust crate |

## Glossary

| Term | Meaning |
| --- | --- |
| Base crate | An independently usable library with only Rust toolchain and thin-rust production dependencies |
| Clean room | Separation between studying existing behavior, writing an independent implementation and comparing results. It applies to a part with a doubtful origin |
| Development tool | A thin-rust crate used only as a development dependency, such as the allocation probe. It may contain unsafe code at a documented boundary |
| Donor | The repository that held a moved part before it came to thin-rust |
| House rule | A rule that every Blackcat Informatics repository follows, known by an identifier such as R-12. This repository records each one it cannot meet under [House rule exceptions](#house-rule-exceptions) |
| Kernel module | The one module of a shipped crate that may contain unsafe code, under the [kernel rule](GOALS.md#maximal-performance), beside a base path without it |
| Census | The duplicate-code detector that checks the helper ledger, records production Clippy evidence and fails a second copy of a thin-rust body in a consumer |
| MSRV | Minimum supported Rust version |
| Provenance inventory | A reviewed record of the origins, rights and file digests for one crate version |

## Contribute

Read the [contribution guide](CONTRIBUTING.md), [code of conduct](CODE_OF_CONDUCT.md)
and [security policy](SECURITY.md). See the [changelog](CHANGELOG.md),
[citation record](CITATION.cff) and [brand guide](docs/BRAND.md).

## License

Choose `MIT OR Apache-2.0 OR MulanPSL-2.0` for code. Documentation uses
`CC-BY-4.0`. See [Licensing](LICENSING.md) and [Provenance](PROVENANCE.md).
