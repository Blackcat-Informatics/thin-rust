<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust implementation plan

Deliver the [project goals](GOALS.md) through independently published Rust
libraries. Start with structured errors and command-line parsing, then
digests and hexadecimal encoding. Begin Zstandard interoperability work
alongside the first delivery.

Moving a capability means reviewing its origin, bringing its source here
or writing it anew, qualifying it with real consumers and retiring the
earlier copy. PurRDF, EntailKit, Isotrip and GMEOW provide the first
workloads. Each release must also work in an unrelated application.

## 1. Establish origin and license checks

Enforce the [origin rule](GOALS.md#verified-origin) and
[license regime](GOALS.md#one-verified-license-regime) from the first
contribution. Record the workspace license expression once and inherit it
in every package. Include the three complete license texts in each release.
Identify executable examples separately from the surrounding prose.

### Move code with a verified origin

1. **Review the origin.** Confirm that every file carries the Blackcat
   Informatics copyright notice and the full license choice. Read the donor
   repository's notices, license inventory and provenance records for the
   paths concerned. Read the revision history for authorship. Search the
   source for references to another implementation, translated algorithms
   and tables derived from external data. One unresolved doubt sends the
   part to the rewrite procedure below.
2. **Move the source.** Bring the files and their tests into a crate under
   `crates/`. Record the donor repository, revision and paths in the crate's
   [inventory](docs/releases.md#prepare-the-package). Fit the workspace
   lints, the minimum Rust version and WebAssembly. Keep separately licensed
   data out of the crate, except for
   [tables from Unicode data](LICENSING.md#generated-tables-from-unicode-data).
3. **Qualify with the consumers.** Each consumer switches on a branch that
   names thin-rust by an exact Git revision, deletes its local copy and
   runs its own behavior and resource checks.
4. **Publish, then switch.** Publish the crate version. Each consumer
   replaces the Git revision with the registry version and then lands.
   A consumer release never carries a Git dependency.
5. **Retire and enforce.** A consumer's ban on copies starts with the change
   that removes its local copy. From then on [Census](docs/census.md) fails
   a body equal to a thin-rust body, a competing crate and a local
   alternative. The donor's retirement revision is recorded here and the
   moved crate is compared with it.

### Rewrite code with a doubtful origin

1. **Specify observable behavior.** Record the relevant standards, public
   inputs and outputs, invariants, errors, resource bounds and compatibility
   obligations. Observe existing products through their public interfaces.
   Describe requirements in original language. Exclude source, implementation
   notes, translated algorithms, upstream pseudocode and test bodies.
2. **Review the inputs.** Record the approved references and their versions,
   provenance and terms. Give the implementation team only the approved
   contract, normative references and independently authored cases. Exclude
   reference code embedded in standards. Anyone exposed to the existing
   implementation of that component stays on the specification or
   verification side. Apply the same separation to automated coding sessions
   and their context.
3. **Implement independently.** Write new Rust, tests, generators and
   documentation. Record authorship, rights to grant all three licenses,
   input references and the origin of generated material. Keep the
   implementation context free of the doubtful source and extracts from it.
4. **Verify independently.** Run other implementations outside the workspace
   as black boxes. Return minimized inputs, expected and observed results
   and the governing requirement. Resolve disagreements against the standard
   and the consumer's published contract.

The [PurRDF Zstandard package notice](https://github.com/Blackcat-Informatics/purrdf/blob/main/crates/zstd/NOTICE)
and [published package metadata](https://crates.io/api/v1/crates/purrdf-zstd/5.1.3)
identify an Apache-2.0 implementation. Build a new Zstandard codec by the
rewrite procedure.

### Check the release archive

Match every packaged file to the reviewed provenance record. Verify SPDX
identifiers, complete license texts, contribution rights, generated outputs
and the resolved normal, build and procedural macro dependency graphs.
Inspect the unpacked archive as well as the checkout. Exercise the checks
with a missing origin, an unexpected dependency, a single-license file and
a generated table without verified inputs. Each must block publication.
Bind the public inventory and verification result to the exact release
archive by digest.

### Keep external data outside the base

Unicode properties, character mappings, HTML entities and word alphabets
can carry independent obligations even when the code reading them is original.
Keep external data, derived tables and their notices in separately distributed
data products outside the base crates. A generator preserves the obligations
of its inputs. A crate that the policy names may carry
[tables generated from Unicode data](LICENSING.md#generated-tables-from-unicode-data)
with their terms.

Provide typed, borrowed table views. The consumer supplies a versioned data
set and pins its identity. Validate the version, bounds and required coverage
before use. Reject missing or incompatible tables explicitly. Never fetch
data at build time or silently reduce Unicode coverage. Operations that need
no table remain usable without one.

## 2. Build a small dependency graph

Use a Cargo workspace with individually published `thin-rust-*` packages.
Create each package with its first working public operation and consumer.
Check registry names before committing a public package name.

- Use Rust edition 2024 and a minimum stable version of 1.101.0.
  Build each library for native targets and `wasm32-unknown-unknown`.
  Verify any advertised `no_std` contract without linking `std`.
- Check the [dependency rules](GOALS.md#thin-by-construction) on every
  target. Declare versions once in the workspace. Record each edge, its
  purpose and the additional code it brings into a real consumer. Reject
  cycles, duplicate versions and dependencies on a product repository.
- Establish a portable baseline before specializing. Compare each native
  and WebAssembly kernel against it, including unaligned inputs, short
  tails, empty buffers and the exact boundary of each supported size.
- Keep each package usable directly from its published archive. Document
  the public contract, errors, panic conditions, resource costs, target
  support, optimization choices and a minimal standalone invocation.

The first delivery establishes the workspace, license and provenance checks,
build and test instructions, glossary and release procedure alongside the
first working libraries. Keep delivery state in the forge.

## 3. Deliver the first two consumer migrations

### First delivery — structured errors and command-line parsing

Move `purrdf-args` into `thin-rust-args`. Its only library dependency is
`thin-rust-error`, the borrowed error inspection moved from `purrdf-hash`,
which depends on nothing. Both ship in dependency order. The
[error contract](docs/contracts/error.md) and
[argument contract](docs/contracts/args.md) define the public behavior
and acceptance cases.

- **Errors.** Expose stable variant codes, typed fields, lists, nested
  records and original causes through a borrowed visitor. Support direct
  inspection without rendering, cloning or allocating a diagnostic string.
  Put generic error conversion macros with this contract. A codec using
  only a conversion macro must have no dependency on a lexer or a hash.
- **Arguments.** Take a caller-supplied slice of `OsString` values and one
  declarative command specification. Derive parsing, help, version output,
  valid choices and structured usage errors from that description. Keep
  environment access, process streams and exit handling in the host.
- **PurRDF.** Switch the real command tree to the new parser and every
  error inspection call site to `thin-rust-error`. Update
  the [layering rules](https://github.com/Blackcat-Informatics/purrdf/blob/main/layers.toml),
  provider ledger and dependency checks in the same migration. The current
  hash root forbids runtime dependencies. Explicitly move the zero-dependency
  guarantee to the new leaves and allow only the named edges that replace
  local bodies. Remove the private parser when its last caller switches.
- **Other commands.** Migrate GMEOW's shared argument declarations, public
  command and developer command together where their types cross boundaries.
  Switch Isotrip's file and conversion forms and EntailKit's help and
  version handling. Keep parser dependencies confined to command packages.

Compare the smallest invocation, a large query, nested commands, repeated
options, missing values, unknown options, arguments after `--` and native
paths that are not UTF-8. Preserve accepted commands, typed refusals, help
bytes, stream selection and exit status. Measure parsing separately from
command execution.

### Second delivery — digests, checksums and byte encodings

Start with `thin-rust-sha2` and `thin-rust-hex`. Implement one-shot and
streaming SHA-256 with fixed-size output, plus strict hexadecimal parsing,
formatting and caller-buffer writes. Keep them separately usable. Complete
the remaining SHA-2 widths and batch operations before replacing the full
provider. Keep digest domains, field order, framing and persistent identity
policy in each consumer.

1. Switch GMEOW's `Form::stable_id` first. Preserve the lower-case hexadecimal
   encoding of the first 12 digest bytes and the existing worked example.
   Exercise empty, short, multi-block and split inputs with independent
   known answers.
2. Switch the other GMEOW SHA-256 callers, including streamed inventories
   and file digests. Verify existing snapshots, cache identities and receipts.
   Check the complete CLI graph after its last old dependency disappears.
3. Switch PurRDF and Isotrip together where they exchange identities.
   Preserve frozen digest bytes, original text spellings and error offsets.
   Keep the word-identity codec and its external alphabet out of hashing.
4. Give EntailKit a safe `no_std` path only. Keep its structural key encoding
   and checker independent of native acceleration. Require unchanged evidence
   and proof results before removing its local digest implementation.

Publish separate units for BLAKE3, the other protocol digests, CRC and
non-cryptographic checksums, fixed-key table hashing and byte framing.
Keep table hashes out of persisted identities. Preserve the distinct
fixed-width, variable-length and textual framing conventions of the callers.

## 4. Complete the general-purpose library family

All families below are in scope. Establish byte scanning, memory accounting
and measurement first. Build collections, execution, arithmetic and Unicode
on those primitives. Deliver each codec with its first working reader or
writer and qualify the full contract before switching consumers.

| Family | Work to move into thin-rust | Acceptance in real consumers |
| --- | --- | --- |
| Byte scanning and text | Byte classes, delimiter search, escapes, percent and base encodings, integer text and bounded output | Preserve byte offsets, exact boundaries, streaming splits and rejected input. Keep RDF grammar productions in PurRDF. |
| Memory and collections | Fallible growth, allocation accounting, shared storage, ordered tables, hash maps and sets, bit sets, typed indices and iterative walks | Exercise overflow, exhaustion, failed growth, deep nesting and deterministic output. Preserve handle width, generation and ownership checks. |
| Execution | Structured parallelism, ordered joins, chunk plans, sorting and stack budgets | Compare PurRDF and GMEOW with one and many workers. Preserve deterministic merge order, cancellation, nested work and threadless execution. Hosts supply pools and stack information. |
| Exact arithmetic | Wide and arbitrary-precision integers, decimals, rationals, checked conversions and rounding. `thin-rust-gcd` gives the greatest common divisor of two `u128` values alone. | Compare exact values and boundary refusals. Preserve lexical identity, datatype promotion and logical equality in the owning engines. |
| Unicode and matching | Normalization, case mapping, folding, character set decoding, regular expressions and glob matching | Use explicit external data versions. Verify captures, replacements, malformed input and bounded search with the relevant conformance cases. |
| Dates and times | `thin-rust-time` reads and writes RFC 3339 text and counts calendar days, written from the RFC under the [time contract](docs/contracts/time.md). | Compare accepted and refused text and instants with the PurRDF timestamp reader. Keep the local values and omitted seconds of TOML in its adapter, and time zone names in the products. |
| Delimited text | `thin-rust-delimited` reads and writes CSV and TSV and splits plain lines in caller storage. | Keep the byte ranges, quotes, null markers and record endings that Isotrip needs for recovery. Check columnar rows and line framing in Isotrip and compare the bytes of the PurRDF writer. |
| Structured data | Independent JSON, JSON Pointer, CBOR, XML, YAML and TOML primitives, with readers and writers separately usable where practical | Preserve number lexemes, duplicate members, order, canonical bytes, nesting limits and location errors. Verify GMEOW's stored CBOR before retiring its existing codec. |
| Compression | DEFLATE, gzip and the rewritten Zstandard implementation | Cross-read frames and dictionaries and verify bounds, stream behavior, corruption handling and required deterministic output. |
| Columnar encoding | General bit packing, run-length coding, Arrow IPC and Parquet physical primitives | Reopen Isotrip and PurRDF outputs with independent readers. Preserve scale, nullability, lists and limits. Keep document-only builds free of columnar dependencies. |
| Measurement | Allocation probes, work counters and a small benchmark harness | Compare the same workload and accounting window across consumers. Keep measurement code out of shipped runtime graphs. |

Keep RDF semantics and SPARQL in PurRDF, proof checking and logical
evaluation in EntailKit, document models and recovery policy in Isotrip,
and vocabulary, product policy and bundle profiles in GMEOW. Complete the
[document and loss registry handoff](https://github.com/Blackcat-Informatics/isotrip/blob/main/docs/releases.md#publish-with-purrdf)
through those existing owners. Keep repository census tooling separate.

### Syntax and transfer readers

thin-rust takes the reusable syntax operations and transfer codecs of the
document formats below. The document definitions, typed models, mappings,
recovery and account of loss stay with isotrip, which owns them under its
architecture. Existing isotrip implementations stay in place until
qualified replacements are available.

| Part | Reason it belongs in thin-rust | Outside data and constraints |
| --- | --- | --- |
| Markdown syntax | A general reader of CommonMark with GitHub extensions is reusable outside isotrip. | Named character references come from a table that the caller supplies; the base crate ships none. Case folding uses a permitted Unicode source with an explicit version. The crate keeps link definitions in a binary radix tree and writes no hash table. |
| Org syntax | A general reader of the Org grammar is reusable outside isotrip. | Unicode general categories come from the existing `thin-rust-regex` Unicode module. The word-character list has no Unicode source, so it is excluded until its origin is independently reviewed and rewritten or verified. |
| MIME structure | The message grammar of RFC 2045, RFC 2046 and RFC 5322 is reusable outside isotrip. | Byte coverage is recorded by the caller, not by the reader. |
| MIME transfer codecs | Base64 and quoted-printable bodies and RFC 2047 encoded words are byte encodings. | Base64 bodies are provided by `thin-rust-base64`, the existing strict RFC 4648 standard-alphabet codec. The byte scanning family above supplies scanning primitives only. Encoded words use a separate header context. |

The crate for each part follows the rewrite or move procedure of this plan,
with its own origin review. No transferred table or implementation has a
doubtful origin.

### Zstandard rewrite

Use [RFC 8878](https://www.rfc-editor.org/rfc/rfc8878) and its published
corrections for the frame format. Apply the window requirement in
[RFC 9659](https://www.rfc-editor.org/rfc/rfc9659) to HTTP content encoding.
Specify encoder choices, training and product profiles separately. Write
original readers, writers, dictionary tooling and optimized kernels.
Keep products on their working provider until the replacement qualifies.

1. Implement bounded header and extent inspection, frame and block decoding,
   checksums, dictionaries, concatenated and skippable frames, and incremental
   reads. Reject truncated data, wrong dictionaries, oversized windows and
   expansion beyond the declared budget.
2. Implement deterministic compression, reusable buffers, level and window
   controls, dictionary creation and training, independent frames, streaming
   finalization, compression bounds and workspace accounting.
3. Cross-decode in both directions with independently built implementations.
   Compare ratio, throughput, latency and peak working memory for empty and
   short records, dictionary workloads and long streams. Require exact bytes
   wherever an identity, frozen vector or deterministic profile depends on
   them. Verify interoperability separately for other valid encodings.
4. Qualify PurRDF GTS and Parquet pages, Isotrip frame admission and
   prior-dependent payloads, and GMEOW's level 12 rsyncable profile with
   independent 64 KiB blocks. Check the final partial block, exact bounds,
   late corruption and cancellation. No failed operation publishes a
   successful product.

## 5. Measure, release and retire

Measure each replacement against the same caller, inputs, target, compiler
and profile. Record both lockfiles and isolate the dependency change under
test. For each root and target, count unique packages by name, version and
source, including the root. Use
`cargo tree --locked --edges normal,build -p <root> --target <target>`.
Report build tools separately from runtime dependencies.

| Initial comparison | What to verify |
| --- | --- |
| `gmeow-lang-form` | The native graph contains 11 packages. Aim for three with the two independent, dependency-free SHA-2 and hexadecimal crates. |
| `gmeow-cli` | Eight of 217 native packages are reachable exclusively through the existing SHA-2 dependency. Count the replacement costs and any remaining transitive paths. |
| `isotrip` | Of 61 native packages, 14 are exclusive to the Arrow format dependency and one to the Parquet format dependency. Preserve the smaller document-only graph of `isotrip-convert`. |
| `purrdf` and `entailkit` | Both library facades have zero third-party packages on WebAssembly. Preserve that property and report added first-party edges explicitly. |

The initial graphs use GMEOW `03d310956`, Isotrip `046fed4`, PurRDF
`90bf3249c` and EntailKit `2839f1a`. Refresh them before each migration.
Measure speed separately and inspect the actual distributed artifacts.

For each delivery, record source size, packaged bytes, dependency changes,
license inventory, cold and incremental build cost, allocation calls,
requested and retained bytes, peak memory and useful work per unit of time.
Check end-to-end behavior alongside microbenchmarks. Explain measurement
noise and regressions. Optimize the implementation until it preserves
correctness and meets the consumer's resource contract. Keep timing out of
correctness tests.

Run focused native tests and the affected WebAssembly builds. Execute
target-specific cases for dispatch, host boundaries and frozen identities.
Run each repository's required gates before landing. Rehearse installation
from packaged artifacts, check the license inventory and publish approved
versions in dependency order. Update consumers through their normal release
workflows, including binding and fuzz locks where applicable.

Switch one production path at a time. Call sites name the thin-rust crate
directly. Keep no forwarding layer or re-export in the consumer. Delete
replaced bodies and remove unused
dependencies as callers switch. Roll back a failed migration by restoring
the previous consumer release and lock together. Keep one active provider
for each operation.

A migration is complete when the crate works on its
own, its release evidence is public, the real consumers pass their behavior
and resource checks, and the old production implementation is gone.
