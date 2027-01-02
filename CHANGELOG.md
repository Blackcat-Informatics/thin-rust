<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Changelog

## Unreleased

- `thin-rust-ecdsa` 0.1.1 — Verify ECDSA over P-384 with SHA-384 and over P-521 with
  SHA-512 in the modules `p384` and `p521`. A key is the uncompressed point of SEC 1 and
  a signature is `r ‖ s` or its DER structure, so a certificate on these curves verifies
  under its issuer. The modules sign nothing. `VerifyError` gains `InvalidEncoding` for
  bytes that are not a signature in DER. The texts of three `KeyError` values hold for
  both forms of a key; their codes and fields are unchanged.

- `thin-rust-stack` 0.1.3 — `on_stack_local` runs a closure on a stack of a stated size
  on the calling thread, so the closure and its value need not be `Send` and the closure
  sees the thread-local values of its caller. The stack is a mapping above a guard page
  on Linux with the GNU C library on x86-64 and 64-bit Arm and on macOS on 64-bit Arm.
  Other native targets return `StackError::Unsupported`. `StackError` gains
  `Unsupported`, `TooLarge` and `Map`. A `Reserve` or a `Level` closes only while the
  context that opened it runs, and changes nothing when dropped in another.

- Add `thin-rust-yaml`, a writer of YAML 1.2 that takes borrowed events and writes block
  or flow layout. The caller sets every limit, and a refusal restores the output string.
  Text that a reader of YAML 1.1 or 1.2 would take for another type gets quotes. Text
  with two dots, such as `1.2.3`, stays plain.

- `thin-rust-hex` 0.1.4 — Give the two digits of one byte with `byte_digits`
  and `byte_digits_upper`, for a caller that writes one escaped byte at a time.

- `thin-rust-json` 0.1.5, `thin-rust-toml` 0.1.1, `thin-rust-mime-transfer`
  0.1.1 and `thin-rust-quoted-printable` 0.1.1 — Take the digits of an
  escaped byte from `thin-rust-hex`. The output is the same. The last three
  gain a dependency on `thin-rust-hex`.

- Add `thin-rust-parquet`, a bounded reader and writer of Parquet files. The reader gives
  the schema before any value, then one column of one row group at a time with its nulls
  and lists. It reads plain data pages of versions 1 and 2, and refuses compression,
  dictionary pages, other encodings and encryption by name. The writer takes the same parts
  and writes plain data pages of version 1, with the same bytes for the same input. The
  caller sets every limit.
- Add `thin-rust-arrow-ipc`, a bounded reader and writer of Arrow IPC streams. The reader
  gives the schema before any value, then one record batch at a time as borrowed columns.
  The writer appends batches to a vector from iterators, and the same values always give
  the same bytes. The caller sets every limit. The crate handles numbers, decimals, dates, times, bytes, text, lists, structs and
  maps, and refuses compression, dictionaries, views, unions and run-end encoding by name.

- `thin-rust-hmac` 0.1.2 — Derive keys from a secret of full strength with HKDF-SHA-256
  of RFC 5869: `hkdf_extract`, `hkdf_expand` and `hkdf` for both steps. An output beyond
  255 blocks of 32 bytes is a typed refusal. The functions allocate nothing and
  overwrite their working values as `hmac` and `pbkdf2` do.

- `thin-rust-json` 0.1.4 — `escape_controls_into` and `escape_controls_pieces` write a
  string body with `\"`, `\\`, `\n`, `\r` and `\t` as short escapes and every other
  control scalar, including BACKSPACE, FORM FEED, DEL and the C1 controls, as `\u00xx`.
  The existing writer keeps its output.

- `thin-rust-toml` — Read and write one document after the other in the same storage
  with `ReadScratch` and `WriteScratch`, which `Reader::new_in` and `Writer::new_in`
  take. A repeated array of tables reuses the names and index entries of an earlier
  element once no statement can name them. The name bytes, entries and branches of a
  document with many elements stop growing; the limit on retained bytes counts as before.

- `thin-rust-markdown` 0.1.2 — Keep the nodes of a `Document` in blocks, so that a
  large document grows without a copy of its nodes and keeps little unused room. A large document
  takes less memory at its peak and after the parse. A parse and a walk take more
  instructions and a large document takes more allocations, which the crate's optimization guide states.

- `thin-rust-markdown` 0.1.1 — Read one document after the other in the same working
  storage with `parse_in` and `Scratch`. Each `Document` stays valid while the
  storage serves the next one. The first pass keeps its lines and nodes in flat
  lists. A large document holds less memory after the change, and each parse makes
  fewer allocations.

- `thin-rust-org` — Give the events of a document to a fallible visitor with
  `Reader::visit`, without a list of them. One `Reader` keeps the index of the task
  words and serves one document after the other.

- `thin-rust-error` 0.1.5 — Report a refused input or the error of a visitor with one
  `VisitError`, whose messages the reader's error states through `VisitMessages`.

- `thin-rust-alloc-probe` 0.1.4 — Measure a repeated run on prepared storage with
  `measure_repeat`, and show a `DetailedMeasurement` as one line.

- Add `thin-rust-x509`, a strict reader of X.509 version 3 certificates in DER with
  ECDSA keys on P-256, P-384 and P-521, alone or as a chain of up to 8. It gives the
  signed bytes, names, validity and extensions without allocating. The extensions
  include the `qcStatements` of RFC 3739 with the types of ETSI EN 319 412-5.

- `thin-rust-binary` 0.1.0 — Read counted binary fields and follow
  relative offsets across borrowed chunks. Each event retains the
  original bit offset and width of its occurrence.

- `thin-rust-base64` 0.1.2 — Write and strictly read the URL and filename safe
  alphabet of RFC 4648 section 5 without padding, with `encode_url_to_slice`
  and `decode_url_to_slice` and their sizing functions.

- `thin-rust-hmac` 0.1.1 — Overwrite the stack of each call with `covered` of
  `thin-rust-stack`, which is a new dependency. The items and the results are
  unchanged.

- `thin-rust-stack` 0.1.2 — Overwrite the stack that secret work used with `covered`
  and `cover_stack`. The new default feature `std` holds every other item; without it
  the crate links `core` only and has no dependency.

- `thin-rust-delimited` 0.1.3 — Read split fields in pieces with `FragmentReader`,
  which keeps at most four bytes of input between chunks. A fallible visitor
  receives the raw spelling and the decoded text of each fragment. All readers
  search long fields in blocks of 32 bytes.

- `thin-rust-zstd` 0.1.2 — Send encoder output to a fallible sink one block at a
  time with `Encoder::write_to`, `flush_frame_to` and `finish_to`. The bytes
  match the vector encoder, and `SinkError` keeps the error of the sink apart
  from the encoder's own.

- `thin-rust-json` 0.1.3 — Read string bodies as written with
  `Reader::next_raw_located`, and decode each once on a caller's account with
  `RawText::decode_with_memory`, with offsets from the start of the document.

- `thin-rust-json-pointer` — Write a reference token to a fallible sink with
  `encode_token_pieces`, and a whole pointer from its names with
  `encode_pointer_pieces`.

- Add `thin-rust-toml`, TOML 1.1 as events that borrow from the input and carry their
  byte ranges, and a writer that gives such events one layout. The caller sets the
  limits of both.

- Add `thin-rust-org` 0.1.0, a reader for Org documents. `parse` returns events
  that cover every byte of the source once, under limits that the caller sets,
  and refuses an undecided spelling with its offset. It needs `alloc` and no
  standard library, and contains no unsafe code.

- Add `thin-rust-cbor-core` for CBOR in fixed storage and `thin-rust-cbor`
  for reusable growable storage. Both expose borrowed events, deterministic
  encoding, bulk integer operations and streaming sequences. NaN keys
  compare by sign and extended significand under RFC 8949 erratum 8589.
  For records that ignore the sign, use
  `with_nan_policy(NaNKeyPolicy::IgnoreSign)` on the reader and writer.

- Add `thin-rust-cbor-typed` and `thin-rust-cbor-derive` for checked
  borrowed records. Use `thin-rust-cddl` to validate a bounded subset of
  CDDL and `thin-rust-cddl-rust` to generate flat required records.

- `thin-rust-json` 0.1.2 — Decode and encode the body of a JSON string with
  `unescape_into` and `escape_into`, with the byte offset of each refusal.
  Decode into a caller's `thin-rust-allocation` account with
  `unescape_into_with_memory` and `unescape_with_memory`, and write pieces to a
  fallible sink with `escape_pieces`. Read the byte range of each event with
  `Reader::next_located`. This adds a dependency on `thin-rust-allocation`.

- `thin-rust-testkit` — Generate strings that match a regular expression with
  `prop::string`, under the new feature `regex`, which is off by default.

- `thin-rust-testkit` 0.1.6 — Correct the origin record: 0.1.5's record misstated
  `src/prop/string.rs` as not moved, and that file is moved in part from PurRDF.
  The package contents differ from 0.1.5 only in the version.

- `thin-rust-testkit` 0.1.5 — `any::<String>()` now excludes control characters, so
  seeded output of that strategy changes for a caller that generates text with it.

- `thin-rust-regex` 0.1.3 — Divide the generated Unicode tables among source
  files of fewer than 5,000 lines each. The tables and the public interface
  are the same.

- Refuse a tracked Rust source file of 5,000 lines or more in the policy check.

- `thin-rust-regex` 0.1.2 — Describe the provided operations in `raf.ttl`, ship a
  search skill with its examples checked as tests, and ship an optimization
  entry point; drop the development dependency on `thin-rust-testkit`.

- Add `thin-rust-par`, parallel work over borrowed data on a pool that the
  caller owns, with ordered results and an in-order path in WebAssembly.

- `thin-rust-multiset` 0.1.3 — Describe the provided operations in `raf.ttl`
  and ship an optimization entry point.

- `thin-rust-allocation` 0.1.2 — Describe the provided operations in `raf.ttl`
  and ship an optimization entry point.

- `thin-rust-stack` 0.1.1 — Describe the provided operations in `raf.ttl` and ship an optimization entry point, and allow one level of difference in a frame-dependent test.

- `thin-rust-sha1` 0.1.2 — Describe the provided operations in `raf.ttl` and state in its documentation that SHA-1 is not collision resistant.

- `thin-rust-md5` 0.1.3 — Describe the provided operations in `raf.ttl` and
  state in its documentation that MD5 is broken for security.

- `thin-rust-ed25519` 0.1.3 — Describe the provided operations in `raf.ttl`
  and state the resource costs of verification in `OPTIMIZATIONS.md`.

- `thin-rust-blake3` 0.1.2 — Format the Debug output of a digest through
  `thin-rust-hex` 0.1.3, which the library now requires at that version.
  Describe the provided operations in `raf.ttl` and ship an optimization
  entry point.

- Add `thin-rust-markdown`, syntax events with source ranges for CommonMark
  0.31.2 and the GitHub extensions, under limits that the caller sets.

- `thin-rust-json` 0.1.1 — Read Unicode escapes through `thin-rust-hex`, a
  new dependency of the library. Drop the development dependency on
  `thin-rust-testkit`.

- `thin-rust-sha2` 0.1.3 and `thin-rust-sha3` 0.1.2 — Describe the provided
  operations in `raf.ttl` and ship an optimization entry point.

- `thin-rust-base64` 0.1.1 — Describe the provided operations in `raf.ttl`
  and ship an optimization entry point.

- `thin-rust-fixed-hash` 0.1.1 — Describe the hashing contract in `raf.ttl`
  and ship an optimization entry point.

- `thin-rust-frame` 0.1.3 — Describe the framing operations in `raf.ttl`, name
  the byte-slice entry point and ship an optimization entry point.

- `thin-rust-aes` 0.1.2 — Seal GCM-SIV texts of whole 256-byte groups with eight
  256-bit VAES registers. Describe the sealing and block operations in
  `raf.ttl`, and ship a skill and an optimization entry point.

- `thin-rust-args` 0.1.3 — Describe the declarative parser in `raf.ttl`, and
  ship a skill and an optimization entry point.

- Add `thin-rust-gcd`, the greatest common divisor of two `u128` values.

- Add `thin-rust-glob`, compiled Unicode glob patterns and ordered pattern sets with
  bounded work, allocation accounting and a caller-driven file-system walk.

- Add `thin-rust-time`, RFC 3339 dates, times and offsets with a chosen
  separator and leap-second policy, one UTC spelling, and calendar days.

- Add `thin-rust-json-pointer`, RFC 6901 JSON Pointer validation, token
  reading and token escaping in caller buffers.

- Add `thin-rust-base64`, strict RFC 4648 base64 in caller buffers, whole or
  in pieces, with typed refusals at byte offsets.

- `thin-rust-testkit` 0.1.4 reads benchmark reports through
  `thin-rust-json`. Use `snapshot::json` for JSON snapshot options.
  The assertion macro works with testkit as the only development dependency.
  The package includes a skill with patterns for chunk-boundary, generated,
  replayed and snapshot tests.

- `thin-rust-byte-search` 0.1.1 finds the first of two delimiters or a
  byte below a threshold in one pass.

- `thin-rust-testkit` 0.1.3 adds exact snapshots and the native
  `cargo thin-snap` review command. It reuses generated inputs and replay
  storage, reduces runner and oracle allocations and adds borrowed fixture,
  process output and diagnostic views.
- `thin-rust-json` 0.1.0 validates and formats JSON events and wire bytes.
  It preserves duplicate keys and number spellings by default. Read one
  document in chunks, stream a single string in parts or process JSON
  Lines with a caller-specified worker limit. Batch events or select raw
  fields while validating the rest. Reuse formatting storage, drain
  ordered output or check duplicate names without changing member order.

- `thin-rust-aes` 0.1.1 adds unpadded AES-256-CBC for protocols with their
  own authentication, in-place trailing tags for GCM and GCM-SIV, and
  single-message GCM with a fresh key. All operations use caller storage.

- `thin-rust-zstd` 0.1.0 reads bounded Zstandard streams, trains dictionaries
  and writes deterministic frames on native targets and WebAssembly.
- `thin-rust-deflate` 0.1.5 adds cost-aware raw compression, parallel gzip
  compression and indexed reads, and reusable zlib buffers. It batches
  literals and Adler-32 sums and uses BMI2 for inflation on supported x86-64
  processors. It requires `thin-rust-crc32` 0.1.1 or later in the 0.1 series.
- `thin-rust-deflate` 0.1.4 reads and writes zlib streams without preset
  dictionaries. Decoding checks the window, output limit and Adler-32 trailer.
- `thin-rust-crc32` 0.1.3 prepares a reusable shift for equal-length suffixes.
- `thin-rust-hex` 0.1.2 decodes fragmented digits with absolute byte offsets.
  `thin-rust-error` 0.1.3 renders bounded messages beside structured errors.
- `thin-rust-frame` and `thin-rust-multiset` 0.1.2 check byte counts before
  writing. Multiset accounting accepts a fallible sink.
- `thin-rust-block` 0.1.3 absorbs fragments and returns a wrapping byte count.
  `thin-rust-md5` 0.1.2 uses it for multipart records.
- `thin-rust-testkit` 0.1.2 checks every two-part split of an input.
  `thin-rust-alloc-probe` 0.1.2 offers fallible process measurements.

- Overwrite the working stack after each operation on a secret in
  `thin-rust-ed25519` 0.1.2.

- `thin-rust-ecdsa` 0.1.0 — Sign and verify with ECDSA and SHA-256 over P-256 and
  secp256k1, with deterministic nonces by RFC 6979, signatures of 64 bytes and
  compressed public keys. `verify` refuses the upper half of `s` and `verify_any_s`
  accepts it. Signing takes time independent of the key.
  `VerifyingKey::coordinates` gives both coordinates of a public key.
- `thin-rust-hmac` 0.1.0 — Authenticate a message with HMAC-SHA-256, at once or in
  parts, and derive a key from a password with PBKDF2-HMAC-SHA-256. The crate is
  written from FIPS 198-1 and RFC 8018. Each call overwrites its working state and
  the stack that it used. This is best effort, and the documentation names what can
  remain.
- `thin-rust-allocation` 0.1.0 — Charge vectors, strings, boxes, heaps, an ordered
  table, shared owners and shared buffers to an account before each allocation, and
  refuse them with a typed error at the limit of the caller. One kernel module makes
  boxes and shared owners in one allocation, beside a safe base path.
- `thin-rust-stack` 0.1.0 — Measure the stack that a thread has left, refuse a deep
  recursion before it overflows, run a closure on a stack of a stated size, and bound
  a recursion by a count of levels.
- `thin-rust-delimited` 0.1.0 reads and writes bounded CSV and TSV in caller
  buffers and splits plain lines. It reports the original byte ranges, quoting
  and record endings needed to reproduce the input.
- `thin-rust-delimited` 0.1.1 reads CSV and TSV in arbitrary chunks
  and sends prepared fields to a fallible sink.
- `thin-rust-deflate` 0.1.3 lends decoded slices to a fallible sink and
  resumes with the refused bytes. Append gzip output to a reusable vector
  with `gzip::decompress_into`.
- `thin-rust-regex` 0.1.0 — Search, capture, split and replace with Unicode regular
  expressions, where one search takes time linear in the text, and read the resolved
  syntax tree of a pattern.
- `thin-rust-regex` 0.1.1 — Share a work budget across ordered searches,
  capture reads and walks. Bound replacement bytes in a caller buffer and
  restore its contents on refusal.
- Add raw process reports, fallible windows, separate resize counts and checked
  resident memory readings in `thin-rust-alloc-probe` 0.1.1. Closing a process
  window now includes both halves of each admitted resize.
- `thin-rust-deflate` 0.1.2 — Stop after the header and at the end of each gzip
  member with `GzipDecoder::feed_member`, which reports whether the header has
  an extra field, a name, a comment or a time. Bound the length of each of the
  three fields. A decoder without these limits accepts what it accepted before,
  and encoded bytes stay the same.
- `thin-rust-block` 0.1.2 — Finish a partial block at a runtime width.
- `thin-rust-fnv` 0.1.1 — Fold borrowed parts or independent suffixes.
- `thin-rust-mix` 0.1.1 — Draw by counter index or fill final word and number slices.
- `thin-rust-crc32` 0.1.2 — Use the tables directly for x86-64 checksums
  and updates shorter than 16 bytes.
- `thin-rust-crc32` 0.1.1 — Combine finalized checksums with a 64-bit suffix length.
- `thin-rust-xxh64` 0.1.1 — Hash borrowed fragments in order or finish a
  borrowed suffix without consuming the prefix.
- `thin-rust-error` 0.1.2 — Skip the work of computing omitted lists and records.
- `thin-rust-allocation` 0.1.1 — Reserve table slots in bulk and build a
  balanced table from strictly increasing keys in linear time.
- `thin-rust-args` 0.1.2 — Reuse command and occurrence buffers and read a
  borrowed view of each invocation.
- `thin-rust-args` 0.1.1 — Prepare declarations, borrow native arguments,
  move or borrow match values and append help into reusable storage.
- `thin-rust-hex` 0.1.1 — Iterate validated digits or decode in place.
  Append long strings in larger chunks.
- `thin-rust-sha2` 0.1.2 — Hash independent borrowed slices in order.
  Finish and reset with a checked buffer or a fixed array.
- In `thin-rust-deflate` 0.1.1, write stored blocks directly and skip gzip
  header checksums when the header omits them. Add `Deflater::restart`,
  `gzip::append_member`, encoder heap and output bounds, and fallible
  reservation. Encoded bytes stay the same.
- Add ordered message batches in `thin-rust-sha1` 0.1.1 and borrowed message
  fragments in `thin-rust-md5` 0.1.1. Both legacy hashers reuse the cleared
  block after finishing.
- Add a buffered output reader and streams from prepared derivation contexts
  in `thin-rust-blake3` 0.1.1.
- Add checked slices, borrowed frame parts, fallible labelled writes and
  single-pass text framing in `thin-rust-frame` 0.1.1.
- `thin-rust-multiset` 0.1.1 — Check population changes for whole slices
  and check order for borrowed streams and slices with fallible sinks.

- Establish the project goals, origin rule and licensing policy.
- Add workspace checks, documentation builds and a per-crate release workflow.
- Define the first two library contracts, compatibility policy and measurements.
- Check source inventories on contribution and run library examples on native
  hosts and WebAssembly. Include Windows path tests for the argument parser.
- Add `thin-rust-hex`, a strict hexadecimal codec that also builds without the
  standard library.
- Add `thin-rust-sha2`, the hash functions SHA-224, SHA-256, SHA-384 and
  SHA-512 for whole messages, streams and batches of short messages.
- Add `thin-rust-blake3`, the hash function BLAKE3 with its keyed, key
  derivation and extended output modes, for whole messages, streams, batches
  and trees over the caller's workers.
- Add `thin-rust-sha3`, the hash functions SHA3-224, SHA3-256, SHA3-384 and
  SHA3-512 and the extendable-output functions `SHAKE128` and `SHAKE256`.
- Add `Sha3::finalize_reset` and `Shake::finalize_into_reset` in
  `thin-rust-sha3` 0.1.1. Reduce the buffer for fixed digests and write
  known-length SHAKE output directly into the supplied slice.
- Add `thin-rust-sha1`, SHA-1 for the formats that require it, for whole
  messages and streams.
- Add `thin-rust-md5`, MD5 for the formats that require it, for whole messages
  and streams.
- Add `thin-rust-block`, the buffer and padding of a partial hash block.
- Add `thin-rust-crc32`, the checksum of gzip, zip and PNG.
- Add `thin-rust-deflate`, a decoder and an encoder for DEFLATE streams and gzip
  files.
- Add `thin-rust-xxh64`, the hash of Zstandard checksums and Parquet Bloom
  filters, for whole slices and streams under any seed.
- Add `thin-rust-fnv`, the hash FNV-1a with 64 bits at run time and at compile
  time.
- Add `thin-rust-mix`, integer mixers and repeatable streams of words and
  numbers for test data.
- Add `thin-rust-fixed-hash`, a hasher with fixed keys for maps and sets that
  must not depend on a random seed. It is built from the AES round, on the
  instructions of the processor or on tables, with the same values.
- Add `thin-rust-frame`, length framing for hash preimages and wire encodings,
  in which two different lists of fields never give the same bytes.
- Add `thin-rust-multiset`, a sum over a multiset of 256-bit digests that
  members join and leave in any order, and the preimage of its identity.
- Add `thin-rust-ed25519`, Ed25519 signatures under one strict verification
  rule and the function X25519, written from RFC 8032 and RFC 7748.
- Sign and verify borrowed message parts in `thin-rust-ed25519` 0.1.1.
  Reuse a prepared public key across checks and borrow the signature bytes
  or the public key of a signing key.
- Add `thin-rust-aes`, authenticated encryption with AES-256 in GCM and GCM-SIV,
  written from FIPS 197, NIST SP 800-38D and RFC 8452. It has a constant-time
  portable form and kernels for x86-64 and 64-bit Arm.
- Add `thin-rust-testkit`, test support without outside packages: property
  tests, a test runner that also works on WebAssembly, benchmarks, golden
  files, scratch directories, frozen answers and an exact rational oracle.
- Add borrowed vector iteration, a compact index for lookup and replay,
  reusable output and in-place shuffle in `thin-rust-testkit` 0.1.1.
  Reduce allocations in recording, property generation, replay encoding,
  benchmark statistics and hex dumps.
- State each requirement of another thin-rust crate once, in the workspace,
  and refuse a crate that states its own.
- Add the macro `debug_non_exhaustive!` in `thin-rust-error` 0.1.1. It
  implements `Debug` for a type from the fields the caller lists and marks
  that others are left out. The release adds a macro and breaks no caller of
  0.1.0, and before 1.0 such an addition is a patch release.
- Move the block buffer of `thin-rust-sha2` into `thin-rust-block`.
  `thin-rust-sha2` 0.1.1 depends on that crate, and its behavior is unchanged.
- Add `SecretArray`, `BlockBuffer::absorb_within` and `BlockBuffer::block_mut`
  in `thin-rust-block` 0.1.1, for words that are overwritten on drop and for a
  block length known as a value. `SecretBytes` is the byte form of
  `SecretArray`. The release adds items and breaks no caller of 0.1.0, and
  before 1.0 such an addition is a patch release.
- Allow unsafe code in one declared and checked kernel module of a shipped
  crate, where it is the optimal form and the base path, which WebAssembly
  uses, does the same task without it.
- Compare a released crate with the archive that crates.io serves, and let a
  repeated release pass over an upload that crates.io already accepted.
- Raise the minimum supported Rust version of every crate to 1.101.0. Each
  crate takes it with its next release. Published versions keep the minimum
  that they declare.
