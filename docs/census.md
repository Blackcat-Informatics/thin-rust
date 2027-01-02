<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# One copy with Census

Each operation has one home. Census, the duplicate-code detector from
`cargo-raf-census`, enforces that in thin-rust and in every project that
uses a thin-rust crate. This chapter gives the rules a consumer adds.

## In thin-rust

`make census` checks the workspace against its `helpers-ledger.ttl` and
`census-debt.ttl` with production Clippy evidence. A body that matches
another body in the workspace fails. `make policy` fails any dependency
of a crate that is not another thin-rust crate, including build and
development dependencies.

Two kinds of copy can escape the workspace check. Census does not
expand macros, so a method emitted by a macro can match a handwritten
method without a finding. Review the macro definition and its invocations
alongside methods of the same name, including backend selectors such as
`all_available`. Renaming a closure parameter can also separate otherwise
equal bodies. Search for the surrounding calls and compare the closures
with their bound names aligned. Move a repeated operation to one home
or record the reason that independent methods must remain separate.

For a review of *parts* of functions, run `make census-embedded`. The
report in `.stage/embedded.nt` is RDF in N-Triples form. Move the report
before running again. Census refuses to overwrite a file. The Unicode
tables need a higher allowance than the default, so this target grants
4 GiB and 16 billion work units. Check the diagnostics for code left
out by the target configuration or by unresolved names. The report
creates no allowances in the duplicate gate.

A `distinct` record in `helpers-ledger.ttl` accepts one exact set of equal
bodies, with its reason. It is the right answer for inherent one-line methods
on unrelated types in independent crates, where a shared crate would add a
dependency for one line. It also covers a body that only composes inherent
methods of its own type, on unrelated types, where one home would need a
public trait that no caller uses for dispatch. It covers the shared and the
exclusive accessor of one private field, `&self` and `&mut self`, which one
safe function cannot express. A body that does more has one home.

`make census` also compares the workspace with each donor listed in
`census-donors.toml`. A donor table is named after the donor's checkout
beside this workspace and gives the full revision at which the donor
deleted the source and the crates retired from it. The check fails when
that revision still holds a body equal to a body of a listed crate. List a
donor in the change that follows its deletion, and add the checkout of
that donor to the hosted workflow in the same change. The comparison
covers function bodies. It does not see the body of a macro, so confirm by
a text search that the donor no longer defines a moved macro.

## Dependency checks

[The dependency policy](../raf-deps.ttl) covers the root workspace.
`make census` checks the [snapshot](../raf-deps-snapshot.ttl) before
any change to duplicate debt. Run `cargo raf-census deps inputs` to list
the files bound to the snapshot. After changing a manifest, lockfile,
toolchain or policy, run `make deps-refresh`, inspect the diff, run
`make census` and commit the snapshot with the change.

The workspace resolves only local packages. Refresh uses an offline
Cargo dry run and leaves the lockfile alone. The input digest is taken
before Cargo runs. A failed capture or a changed input during capture
leaves the previous snapshot in place. The check needs no network or
live registry observations.

Use `make deps-scan` to compare declarations and source against all
workspace provider definitions. Review each suggestion in its caller.
For example, parsing a JSON escape has different error and position
requirements from decoding a byte string. The scan does not change
the package policy or adopt any debt.

These places keep their own code after review:

| Place | Suggestion | Reason |
| --- | --- | --- |
| `hexadecimal` in `crates/thin-rust-toml/src/scan.rs` | `thin_rust_hex::nibble` | The reader checks the range of the code point after each digit. With `nibble` it took 63% longer on 2,000 escapes than with `char::to_digit`, as release builds on one pinned core of an x86-64 host |
| `crates/thin-rust-json/tests/string.rs` | `thin_rust_hex::Lower` | The test states the expected escape with the standard formatter, apart from the crate that the writer uses |

## Provider definitions

Each crate ships a `raf.ttl` definition in its package root. The definition
names public entry points, competing packages where known, and behavior to
check before adoption. A suggestion may cover only part of a package.
The consumer selects enforcement and the source revision.

The Census gate runs `cargo raf-census deps validate-provider` at the
workspace root. Use public paths that the source index can resolve.
For an exported macro outside that index, name the public module and
describe the macro in the caveat.

A crate can ship a focused `skills/NAME/SKILL.md` and an
`OPTIMIZATION.md` entry point for discovery. Keep detailed measurements
in `OPTIMIZATIONS.md`. Include each file in the reviewed archive
inventory and verify its digest by the [release procedure](releases.md).

## Discover dependency guidance

From the workspace root, rank guides for the dependencies of a file.
Open the selected document with the digest from the result.

```sh
cargo raf-census discovery-skills --file crates/thin-rust-aes/src/lib.rs --task "avoid allocation"
cargo raf-census discovery-skills --dependency thin-rust-block --open DIGEST
```

From a consumer with a locked direct dependency on `thin-rust-json`, run
`cargo raf-census discovery-skills --dependency thin-rust-json --task "stream JSON Lines"`.
Replace `--task` and its value with `--open DIGEST` to read one result.
For the streaming skill, add `--reference references/fragments.md` to
open its example of a string split across buffers.

For a local dependency outside the workspace, pass
`--local PACKAGE=PATH` on both commands with the path to its workspace.
See the [discovery contract](https://github.com/Blackcat-Informatics/rust-agentic-foundations/blob/main/docs/capabilities/census-guidance.md)
for source selection and installation.

On a trusted Linux checkout, review [the skill policy](../raf-skills.ttl)
and run `make skills` after setup or a tool update. This installs the
built-in discovery skill and each dependency skill that the policy approves
by digest in the two configured directories. Reload the skill inventory.
The commit hook and CI never sync skills.

## In a consumer

A consumer adopts a crate in the change that deletes its local copy. The
same change adds three rules. None of them starts earlier, so code that
still waits for its move does not fail the consumer's checks.

### Ban copies

Add the family reference to `helpers-ledger.ttl` and seal the ledger again.

```sh
printf '%s\n' '<> <https://blackcatinformatics.ca/raf/report/1#reference> "thin-rust-*" .' >> helpers-ledger.ttl
cargo raf-census reseal --in-place
```

A reference that no job names as a home bans every copy. A function or
forwarding shim whose normalized body equals a body in a `thin-rust-*`
dependency is a `REFERENCE-COPY` finding. No debt record can hold it. The
reference refuses when the consumer depends on no `thin-rust-*` package.

Seal the registry packages when running the check. State the complete
feature set of each sealed package as the consumer enables it. A crate
without features takes an empty set. `thin-rust-error`, `thin-rust-hex`,
`thin-rust-blake3`, `thin-rust-sha1`, `thin-rust-sha2`, `thin-rust-crc32`,
`thin-rust-deflate`, `thin-rust-fixed-hash`, `thin-rust-frame`,
`thin-rust-ed25519`, `thin-rust-aes`, `thin-rust-hmac`, `thin-rust-ecdsa`, `thin-rust-regex`,
`thin-rust-allocation` and `thin-rust-glob` have the default feature `std`. A consumer
that builds without the standard library states an empty set for them. For `thin-rust-json`,
state an empty set by default or `std` for native scoped workers.

```sh
cargo raf-census check \
  --seal-registry 'thin-rust-*' \
  --registry-features thin-rust-error=default,std \
  --registry-features thin-rust-byte-search= \
  --registry-features thin-rust-json= \
  --registry-features thin-rust-toml= \
  --registry-features thin-rust-yaml= \
  --registry-features thin-rust-args= \
  --registry-features thin-rust-arrow-ipc= \
  --registry-features thin-rust-delimited= \
  --registry-features thin-rust-hex=default,std \
  --registry-features thin-rust-base64= \
  --registry-features thin-rust-json-pointer= \
  --registry-features thin-rust-cbor= \
  --registry-features thin-rust-parquet= \
  --registry-features thin-rust-quoted-printable= \
  --registry-features thin-rust-mime-transfer= \
  --registry-features thin-rust-time= \
  --registry-features thin-rust-gcd= \
  --registry-features thin-rust-glob=default,std \
  --registry-features thin-rust-blake3=default,std \
  --registry-features thin-rust-block= \
  --registry-features thin-rust-md5= \
  --registry-features thin-rust-sha1=default,std \
  --registry-features thin-rust-sha2=default,std \
  --registry-features thin-rust-sha3= \
  --registry-features thin-rust-crc32=default,std \
  --registry-features thin-rust-deflate=default,std \
  --registry-features thin-rust-xxh64= \
  --registry-features thin-rust-fnv= \
  --registry-features thin-rust-mix= \
  --registry-features thin-rust-fixed-hash=default,std \
  --registry-features thin-rust-frame=default,std \
  --registry-features thin-rust-multiset= \
  --registry-features thin-rust-ed25519=default,std \
  --registry-features thin-rust-aes=default,std \
  --registry-features thin-rust-hmac=default,std \
  --registry-features thin-rust-ecdsa=default,std \
  --registry-features thin-rust-x509= \
  --registry-features thin-rust-regex=default,std \
  --registry-features thin-rust-allocation=default,std \
  --registry-features thin-rust-stack= \
  --registry-features thin-rust-par= \
  --registry-features thin-rust-testkit=
```

The command reads each archive from Cargo's registry cache and compares
it with the checksum in `Cargo.lock`. Run `cargo fetch --locked` first.

### Ban competing crates

Deny the packages that do the same job in `deny.toml`. The table lists
the first ones for each thin-rust crate. It names none for `thin-rust-mix`,
`thin-rust-frame`, `thin-rust-multiset`, `thin-rust-allocation` and
`thin-rust-cbor`.
`thin-rust-testkit` and its packages concern development dependencies alone.

| thin-rust crate | Denied packages |
| --- | --- |
| `thin-rust-error` | `anyhow`, `eyre`, `miette`, `snafu`, `thiserror` |
| `thin-rust-args` | `argh`, `bpaf`, `clap`, `getopts`, `gumdrop`, `lexopt`, `pico-args`, `structopt`, `xflags` |
| `thin-rust-arrow-ipc` | `arrow-ipc` |
| `thin-rust-delimited` | `csv`, `csv-core` |
| `thin-rust-toml` | `toml` |
| `thin-rust-yaml` | `serde_yaml`, `serde_yml` |
| `thin-rust-hex` | `base16ct`, `const-hex`, `data-encoding`, `faster-hex`, `hex`, `hex-simd` |
| `thin-rust-json-pointer` | `jsonptr`, `json-pointer` |
| `thin-rust-time` | `chrono`, `jiff`, `time` |
| `thin-rust-base64` | `base64`, `base64-simd`, `base64ct`, `data-encoding` |
| `thin-rust-parquet` | `parquet` |
| `thin-rust-quoted-printable` | `quoted_printable` |
| `thin-rust-mime-transfer` | `rfc2047-decoder` |
| `thin-rust-markdown` | `comrak`, `markdown`, `markdown-it`, `pulldown-cmark` |
| `thin-rust-org` | `orgize` |
| `thin-rust-gcd` | `gcd`, `num-integer` |
| `thin-rust-glob` | `glob`, `globset`, `wax` |
| `thin-rust-mime` | `mail-parser`, `mailparse` |
| `thin-rust-blake3` | `blake3` |
| `thin-rust-block` | `block-buffer`, `block-padding` |
| `thin-rust-md5` | `md5`, `md-5`, `md5-asm` |
| `thin-rust-sha1` | `sha1`, `sha-1`, `sha1-asm`, `sha1_smol`, `sha1collisiondetection` |
| `thin-rust-sha2` | `sha2`, `sha2-const`, `sha2-const-stable`, `sha256` |
| `thin-rust-sha3` | `keccak`, `sha3`, `shake`, `tiny-keccak` |
| `thin-rust-crc32` | `crc`, `crc-catalog`, `crc-fast`, `crc32fast` |
| `thin-rust-deflate` | `flate2`, `libdeflater`, `libz-sys`, `miniz_oxide`, `zlib-rs`, `zune-inflate` |
| `thin-rust-xxh64` | `twox-hash`, `xxhash-c`, `xxhash-rust` |
| `thin-rust-fnv` | `fnv`, `fnv_rs`, `const-fnv1a-hash` |
| `thin-rust-fixed-hash` | `ahash`, `foldhash`, `fxhash`, `rustc-hash`, `wyhash` |
| `thin-rust-ed25519` | `curve25519-dalek`, `ed25519`, `ed25519-compact`, `ed25519-dalek`, `ed25519-zebra`, `x25519-dalek` |
| `thin-rust-aes` | `aes`, `aes-gcm`, `aes-gcm-siv`, `aes-soft`, `aesni`, `cbc`, `ghash`, `polyval` |
| `thin-rust-hmac` | `fastpbkdf2`, `hkdf`, `hmac`, `hmac-sha256`, `pbkdf2` |
| `thin-rust-ecdsa` | `ecdsa`, `k256`, `libsecp256k1`, `p256`, `rfc6979`, `secp256k1`, `secp256k1-sys` |
| `thin-rust-x509` | `x509-cert`, `x509-certificate`, `x509-parser` |
| `thin-rust-regex` | `fancy-regex`, `onig`, `pcre2`, `regex`, `regex-automata`, `regex-lite`, `regex-syntax` |
| `thin-rust-stack` | `psm`, `recursive`, `stacker` |
| `thin-rust-par` | `rayon`, `rayon-core`, `scoped_threadpool`, `threadpool` |
| `thin-rust-testkit` | `criterion`, `divan`, `expect-test`, `goldenfile`, `insta`, `libtest-mimic`, `proptest`, `quickcheck`, `tempfile`, `wasm-bindgen-test` |

### Ban local alternatives

Declare one enforced job for each adopted crate. Its home is the crate's
public interface. Its forbidden patterns name the paths of the denied
packages and the local constructs that would replace the crate, such as a
second trait for field inspection or an option loop over the process
arguments outside the host binary.
