<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Package releases

The [Release workflow](../.github/workflows/release.yml) handles one
version of one library. Dispatch it manually. Pushing a tag alone does
nothing. Publish a dependency before the first release of a crate that
needs it. A later release of the dependency does not hold up that crate:
the [cutoff](#package-the-dependency-versions-of-the-commit) keeps newer
versions out of the archive.

## Prepare the package

Choose a three-part version under the [compatibility policy](compatibility.md)
and inherit the metadata and lints in
the [workspace](../Cargo.toml). Include a README, the three complete code
license texts at the crate root and the reviewed source. A package can
use relative symlinks to the root license texts. Verify their contents in
the archive. Keep separately licensed data outside the crate. A crate with
[tables from Unicode data](../LICENSING.md#generated-tables-from-unicode-data)
states its own license expression and adds `LICENSE-UNICODE`.

Check the original files against the [provenance requirements](../PROVENANCE.md#library-contributions).
Create `provenance/<crate>.json` with the first contribution. The local
hook and CI check the file against the checkout before release.

| Field | Required value |
| --- | --- |
| `crate`, `version` | Package name and version as strings |
| `license` | The exact [code license expression](../LICENSING.md#code), or that of a crate with [tables from Unicode data](../LICENSING.md#generated-tables-from-unicode-data) |
| `origin` | For moved source, the donor repository, revision and paths. For rewritten source, the authorship and approved references. Evidence of rights in both cases |
| `review` | The review record for those claims |
| `files` | An object mapping each reviewed archive path to its lowercase SHA-256 digest |
| `unshipped` | An optional object mapping each reviewed package file excluded from the archive to its lowercase SHA-256 digest, including excluded tests and benchmarks |
| `generated` | An object mapping each generated source path to evidence of its inputs, terms and generator. Use `{}` when there are none. |
| `data` | For a crate with tables from Unicode data, an object mapping each tracked data file, by its path in the repository, to its lowercase SHA-256 digest. Absent for every other crate |
| `dependencies` | An object mapping every crate in the packaged lockfile, direct and transitive, to its archive digest. Use `{}` for a leaf. The value is `null` while crates.io does not serve that version. Before an unreleased crate is released, its entries are the locked closure of its manifest: the gate in `tools/check.py` fails on a missing, extra or mismatched entry. Release checks require an exact match to the packaged lockfile. |

Use paths relative to the package root. List `Cargo.toml.orig` with the
digest of the original manifest, `README.md` and all packaged Rust and
Markdown sources and the package root `raf.ttl` in `files`. The verifier handles the license texts and
Cargo's normalized manifest, lockfile and Git metadata separately. It
rejects additional files. Review the actual inputs before approving their
digests. Use `sha256sum` on the reviewed bytes. Keep inventory paths
unique across both file lists. Automated checks cannot establish
an origin.

## Package the dependency versions of the commit

`cargo package` resolves one crate against crates.io and writes the highest
compatible version of each dependency into the archive's `Cargo.lock`. A
release needs the versions that its own commit holds. Each Cargo command
that builds the archive therefore runs with a publication cutoff, and Cargo
ignores every version published after it.

- The cutoff lies one second after the publication time of the newest
  dependency version that the inventory names. A crate without dependencies
  has no cutoff: its value is `0`, Cargo's default.
- The inventory must name every dependency of the crate's manifest. The
  command fails and names each one that is missing.
- `tools/release.py --cutoff` reads the publication times from the crates.io
  index. It writes the cutoff to the log and prints the value of
  [`CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE`](https://doc.rust-lang.org/nightly/cargo/reference/config.html#registryglobal-min-publish-age).
  The value is an age, counted back from the start of the Cargo command, so
  compute it directly before each command.
- The cutoff needs Cargo `1.100` or newer. The [toolchain file](../rust-toolchain.toml)
  selects the nightly Cargo that packages. The minimum Rust version of the
  libraries is separate and packages nothing.
- crates.io must serve each dependency at the version that the workspace
  holds, with the checksum that the inventory names. The command fails and
  names the dependency and that version if it is absent, yanked or different.
- The archive check compares the version and checksum of every locked
  dependency. It fails if Cargo locked an older version than the workspace
  holds: publish the workspace's version first. It fails if Cargo locked a
  newer one: package under the cutoff. If that version was published before
  the cutoff, the workspace and the inventory need it.
- Package one crate at a time. Packaging several together replaces a
  registry checksum with a local one.

A short window remains. The age is computed just before each Cargo command,
so the cutoff moves later by the time between the two. `cargo publish`
packages the crate once more, after the archive check and the comparison of
the rebuild. A dependency version published or yanked inside that window can
change the uploaded archive. The comparison of the served digest after the
upload is the check that covers this case. It fails the release, and the
uploaded version stays on crates.io.

Dry runs verify the cutoff, and one publication proves it. The release of
`thin-rust-deflate` 0.1.0 packaged under a cutoff taken from
`thin-rust-crc32` 0.1.0: the upload succeeded, Cargo's wait for the new
version ended, and crates.io serves the rehearsed digest.

## Rehearse

Set `CRATE` to the name of a workspace library. Run from a clean checkout
after reviewing the inventory. Cargo must be able to resolve every
published dependency.

```sh
make portable test
stem=$(python3 -B tools/release.py --crate "$CRATE")
age=$(python3 -B tools/release.py --crate "$CRATE" --cutoff)
CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE="$age" cargo publish --locked --dry-run --package "$CRATE"
age=$(python3 -B tools/release.py --crate "$CRATE" --cutoff)
CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE="$age" cargo package --locked --package "$CRATE"
python3 -B tools/release.py --crate "$CRATE" --archive "target/package/$stem.crate"
```

Dispatch a hosted rehearsal on the reviewed commit on `main`.

```sh
gh workflow run release.yml --ref main -f crate="$CRATE" -f publish=false
```

The workflow runs the Rust checks, rehearses the upload and verifies the
packaged files. It generates an SPDX bill of materials from the unpacked
crate. The `release` artifact contains the crate, reviewed inventory,
bill of materials and `SHA256SUMS`. GitHub records build provenance for
the three files and a bill of materials attestation for the crate.
The workflow verifies both kinds of attestation. A rehearsal publishes
no package or GitHub release.

Add `-f target=github` to rehearse a release to GitHub alone. The run then
also makes the [comparison with crates.io](#publish) of such a release. The
archive records its commit, so rehearse a published version on its release tag.

## Configure publishing

Create the GitHub environment `release`. Restrict deployments to protected
tags matching `thin-rust-*-v*` and review the workflow at the tagged commit.
The environment asks for no approval: a dispatched release publishes once
its checks pass, so the dispatch is the act that needs the authorization. Enable GitHub artifact attestations for
the repository.

Configure [crates.io trusted publishing](https://crates.io/docs/trusted-publishing)
for each existing library. Use organization `Blackcat-Informatics`,
repository `thin-rust`, workflow `release.yml` and environment `release`.
Keep registry credentials out of repository secrets.

crates.io accepts a publisher entry only for a crate that exists, so a new
crate name starts with a holder. The holder is version 0.0.0: a manifest
with an empty `[workspace]` table, the license texts, a README and an empty
library. Place it in the ignored `.stage/` directory of the repository, so the
publication wrapper finds the repository from the manifest, and publish it with
`cargo publish --manifest-path` after its own authorization. Add the publisher
entry on the settings page of the crate, then release the
first usable version through the workflow. Yank the holder once the index
serves that version and shows it as not yanked.

## Publish

After a successful rehearsal and release authorization, tag the reviewed
commit on `main` as `<crate>-v<version>`. Dispatch **Release** on that tag
with the digest that `SHA256SUMS` of the rehearsal gives for the archive.

```sh
gh workflow run release.yml --ref "$CRATE-v$VERSION" -f crate="$CRATE" -f publish=true -f target=all -f digest="$DIGEST"
```

A publishing run without the digest stops before it packages. The archive
records its commit, so a run on another commit than the rehearsed one builds
another digest and stops before any upload or attestation. The toolchain is
not pinned to a date, so a later Cargo can also give the same commit another
digest. The run stops then as well: rehearse the commit again and release
with the new digest.

Dispatch one release at a time and wait for its run to end. The workflow
runs one release at a time and holds at most one more in its queue: a
further dispatch cancels the run that is queued.

Choose `rust` for crates.io or `github` for GitHub Releases alone. With
`all`, crates.io runs first. The registry job compares the rebuilt archive
with the attested bytes, then asks crates.io for the version. It requests
short-lived credentials and uploads only when crates.io lacks the version.
Where crates.io already holds it, the job passes over the upload if the
served digest is that of the built archive and fails if it differs. The
job ends once crates.io serves the built archive. A failed read of the index
after an upload counts as one attempt, and the wait goes on.

With `github`, the run compares the archive with crates.io before it attests
any file. It fails if crates.io serves other bytes for the version or has it
yanked. It goes on if crates.io lacks the version.

The same comparison runs by hand against a packaged crate.

```sh
python3 -B tools/release.py --crate "$CRATE" --archive "target/package/$stem.crate" --registry verify
```

A GitHub release is immutable once published, so one call creates it with
every file. The job then downloads the files and compares them with the
attested ones. A repeated run only compares. It fails if the release is a
draft, which an interrupted call can leave: delete the draft and rerun the job.

A publishing job runs in the environment `release`, which admits only the
protected release tags. With `all` or `rust`, the `crates-io` job enters it
before the upload. With `all`, the `github` job runs only after `crates-io`
succeeds, so a failed upload publishes nothing on GitHub. With `github`,
the `github` job enters it.

If a job fails after an upload, mend the cause and rerun the failed jobs of
the same run. If only GitHub publication remains, select `github`. Never move
a published tag or replace an existing version.

## Verify a download

Run these commands in a directory containing the release assets.

```sh
sha256sum --check --strict SHA256SUMS
repo=Blackcat-Informatics/thin-rust
signer="$repo/.github/workflows/release.yml"
gh attestation verify ./*.crate --repo "$repo" --signer-workflow "$signer"
gh attestation verify ./*.crate --repo "$repo" --signer-workflow "$signer" \
  --predicate-type https://spdx.dev/Document/v2.3
```
