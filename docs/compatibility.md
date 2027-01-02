<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Compatibility

Version each crate independently. The unit of compatibility is the
documented behavior a caller can rely on for a given package version.

| Change | Version decision |
| --- | --- |
| Fix a defect within the documented contract | Patch release |
| Add behavior without breaking existing callers | Minor release at or above 1.0. Patch release in the 0.x series, where Cargo treats a new minor version as incompatible and two crates on different minor versions would not share one type. |
| Raise the minimum Rust version | Minor release at or above 1.0. Patch release in the 0.x series. The changelog names the new minimum. |
| Break a public contract at or above 1.0 | Major release |
| Break a public contract in the 0.x series | Advance the minor version and reset the patch level. Do not promise compatible upgrades between 0.0.x releases. |

Apply the [Cargo compatibility rules](https://doc.rust-lang.org/cargo/reference/semver.html).
Before 1.0, a patch release carries compatible corrections and additions,
and a new minor version marks a break. Explain
breaking changes and their migration in the changelog before publication.

## What callers can rely on

- Preserve public paths, type identity, bounds, lifetimes, trait
  implementations and documented macro use. Check exhaustive matching
  before adding a variant. Keep error codes, field types and meanings
  stable within a compatible series.
- Preserve documented outputs, ordering, failure positions, native path
  handling, panic conditions and resource bounds. Treat changes to
  guaranteed allocation behavior and host capabilities as contract
  changes. An optimization must preserve results on every supported target.
- Keep WebAssembly support, any promised `no_std` support and the license
  choice. A higher minimum compiler requires an explicit compatibility
  decision and the release that the table names. Cargo reads the declared
  minimum. It keeps an earlier version for an older compiler by default only
  where the caller's workspace uses resolver 3, the default of edition 2024.
  Another caller sets [`resolver.incompatible-rust-versions`](https://doc.rust-lang.org/cargo/reference/config.html#resolverincompatible-rust-versions)
  to `fallback` or selects the earlier version itself.
  The [project goals](../GOALS.md) govern dependency and license changes
  across every version.

## Check a proposed release

Compile the smallest affected caller against the last compatible release
and the candidate with the same options. Exercise the documented cases
on both, including refusals. Identify each intentional difference and
check downstream packages whose public types cross the changed boundary.
A first release uses the contract cases and a caller outside the donor
project as the baseline.

A requirement on another thin-rust crate is a floor, such as `0.1.3`, and
never an exact one. `[workspace.dependencies]` states each floor once and
every crate inherits it. The floor is the lowest release that every crate
of the workspace can use. A crate that needs a later addition raises it,
and it is never lowered. Two crates share a
release only where one shows the other's types in its public interface.
`thin-rust-args` returns `thin-rust-error` types, so a breaking release
of `thin-rust-error` needs a release of `thin-rust-args`.

Change a dependent crate only when its requirements or behavior change.
Publish dependencies first. Keep consumers on one compatible copy of a
shared public type. Use the [release guide](releases.md) to qualify the
archive and update real consumers through their own release procedures.
