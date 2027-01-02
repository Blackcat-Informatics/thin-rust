<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# How to optimize with thin-rust

Decide what the caller needs before measuring: the operation, its inputs,
the limits and the target. Hold them fixed across runs. The
[measurement guide](measurements.md) defines the baseline format and the
conditions to record.

See [General optimizations and crate structure](GENERAL_OPTIMIZATIONS_AND_STRUCTURE.md)
for shared design choices and a measurement checklist.

## Choosing an operation

- Prefer the operation that borrows its input and writes to a buffer the
  caller owns. An allocating convenience exists for the common case.
- Take one crate for one job. A crate brings only the thin-rust crates its
  own work requires, so the cost of a capability is visible in the graph.
- Pass explicit limits. A refusal at a limit costs less than work that
  runs out of memory.

## Measuring a change

Measure the complete calling operation as well as the hot loop. Record
elapsed time, allocation calls, requested bytes, peak live bytes and
retained bytes separately. Compare the same workload on a native host and
in WebAssembly before attributing a gain to a specialized kernel.

## Crate guides

Each crate under `crates/` keeps an `OPTIMIZATIONS.md` with six sections.
Write a short **Resources** paragraph for the [crate index](capabilities.md),
then cover **Automatic**, **Opt-in**, **Maximum throughput**, **Minimum memory** and
**Trade-offs**. Link each guide once in this table. `make policy` checks
the guides and the table together. Rebuild the index offline with
`python3 -B tools/capabilities.py`. After publication add `--refresh` to
read the registry and check each archive against its SHA-256 digest.
Review both the index and the snapshot before committing them.

| Package | First choice |
| --- | --- |
| [`thin-rust-alloc-probe`](../crates/thin-rust-alloc-probe/OPTIMIZATIONS.md) | Open a thread window in tests. Use `try_measure_process` for parallel work with separate resize counts. |
| [`thin-rust-allocation`](../crates/thin-rust-allocation/OPTIMIZATIONS.md) | Reserve the known size once with `Memory::reserve` or `Memory::collect`. Build an ordered table from increasing keys with `OrderedTable::from_sorted`. |
| [`thin-rust-error`](../crates/thin-rust-error/OPTIMIZATIONS.md) | Stop a visit with `inspect` once the answer is known, and enter a cause only when its code calls for it. Keep the structured value beside a bounded message with `render_into`. |
| [`thin-rust-args`](../crates/thin-rust-args/OPTIMIZATIONS.md) | Use `parse_spec` once or keep a prepared workspace for repeated borrowed parses. |
| [`thin-rust-binary`](../crates/thin-rust-binary/OPTIMIZATIONS.md) | Reuse the event buffer and read nearby regions together to limit chunk crossings. |
| [`thin-rust-byte-search`](../crates/thin-rust-byte-search/OPTIMIZATIONS.md) | Search for two delimiters and an optional control range together. Reuse a table for a custom byte class. |
| [`thin-rust-delimited`](../crates/thin-rust-delimited/OPTIMIZATIONS.md) | Borrow fields with `Reader` or `StreamReader`, take long fields in pieces with `FragmentReader` and size the next write with `Writer::prepare`. |
| [`thin-rust-json`](../crates/thin-rust-json/OPTIMIZATIONS.md) | Select fields with `Reader`, partition JSON Lines, stream large strings with `FragmentReader` and drain ordered output. |
| [`thin-rust-toml`](../crates/thin-rust-toml/OPTIMIZATIONS.md) | Take decoded text from `Located::text`, which borrows unless the source has an escape. Set every field of `ReadLimits` from your format, and bound the text of an event before a `Writer` gets it. Pass a `ReadScratch` from one document to the next when you read many. |
| [`thin-rust-yaml`](../crates/thin-rust-yaml/OPTIMIZATIONS.md) | Send strings as `Style::Text` and numbers, Booleans and null as `Style::Plain`. Keep one `Workspace` and one output string for many documents. Call `Writer::drain` between events for a long stream. |
| [`thin-rust-hex`](../crates/thin-rust-hex/OPTIMIZATIONS.md) | Use `HexDecoder` for arbitrary chunks, `decoded_bytes` for a checked iterator, `decode_to_slice` for separate output or `decode_in_place` for disposable input. |
| [`thin-rust-base64`](../crates/thin-rust-base64/OPTIMIZATIONS.md) | Write into a kept buffer with `encode_to_slice`, or `encode_url_to_slice` for the URL-safe unpadded form. Read text that arrives in pieces with `Base64Decoder`. |
| [`thin-rust-quoted-printable`](../crates/thin-rust-quoted-printable/OPTIMIZATIONS.md) | Size a buffer with `encoded_len` or `decoded_len`, then write with `encode_to_slice` or `decode_to_slice`. |
| [`thin-rust-mime-transfer`](../crates/thin-rust-mime-transfer/OPTIMIZATIONS.md) | Write a body into a kept buffer with `encode_base64_body`. Read with `Foreign::Refuse` where the message rules allow it. |
| [`thin-rust-markdown`](../crates/thin-rust-markdown/OPTIMIZATIONS.md) | Set `Limits::nodes` from the memory that a document may use. Read the source by the range of an event when the text as written is enough. Keep one `Scratch` for `parse_in` when you read many documents. |
| [`thin-rust-org`](../crates/thin-rust-org/OPTIMIZATIONS.md) | Slice the source by the range of an event instead of copying it. Events fill at most 72 bytes times `Limits::occurrences` on a 64-bit target, so a lower limit lowers that memory. Use `Reader::visit` when you do not need the list. |
| [`thin-rust-mime`](../crates/thin-rust-mime/OPTIMIZATIONS.md) | Lend one `Open` slice to `Reader` for every message. Stop the iterator after the part that is wanted. |
| [`thin-rust-json-pointer`](../crates/thin-rust-json-pointer/OPTIMIZATIONS.md) | Validate a pointer with `validate` and read its tokens with `Tokens`. Decode each token into a buffer you keep with `decode_token_to_slice`. |
| [`thin-rust-arrow-ipc`](../crates/thin-rust-arrow-ipc/OPTIMIZATIONS.md) | Refuse a stream by its schema before `next_batch`. Match `Array::values` once for each column and iterate inside the match. Ask `all_valid` once. Declare fields without nulls as `required` when writing. |
| [`thin-rust-cbor`](../crates/thin-rust-cbor/OPTIMIZATIONS.md) | Read events with `Reader` without copying strings. Send map keys in ascending order and append to a kept buffer with `encode_into`. |
| [`thin-rust-cbor-core`](../crates/thin-rust-cbor-core/OPTIMIZATIONS.md) | Use `Reader::<Fixed>::new` and `Writer::<Fixed>::new` for complete items. |
| [`thin-rust-cbor-typed`](../crates/thin-rust-cbor-typed/OPTIMIZATIONS.md) | `from_slice` and `to_slice` use the default `Fixed` storage. |
| [`thin-rust-cbor-derive`](../crates/thin-rust-cbor-derive/OPTIMIZATIONS.md) | Add `#[derive(Encode, Decode)]` and select `#[cbor(array)]` for named fields in declaration order, `#[cbor(map)]` for named fields with integer labels or `#[cbor(index)]` for a unit enum. |
| [`thin-rust-cddl`](../crates/thin-rust-cddl/OPTIMIZATIONS.md) | Compile once with `Schema::compile`. |
| [`thin-rust-cddl-rust`](../crates/thin-rust-cddl-rust/OPTIMIZATIONS.md) | Pass a compiled schema, root rule, ASCII model name and `core::fmt::Write` destination to `generate`. |
| [`thin-rust-time`](../crates/thin-rust-time/OPTIMIZATIONS.md) | Reuse one buffer of `Instant::MAX_TEXT_LEN` bytes for each write. Compare `Instant` values rather than texts. |
| [`thin-rust-gcd`](../crates/thin-rust-gcd/OPTIMIZATIONS.md) | Call `gcd` in a `const` item for values known at compile time. |
| [`thin-rust-glob`](../crates/thin-rust-glob/OPTIMIZATIONS.md) | Compile each pattern once and reuse it. Match a `CompiledGlobSet` once per candidate, with a workspace you keep. |
| [`thin-rust-blake3`](../crates/thin-rust-blake3/OPTIMIZATIONS.md) | Use `hash` for a whole message. Read extended output directly in large pieces or call `buffered()` for short reads. |
| [`thin-rust-block`](../crates/thin-rust-block/OPTIMIZATIONS.md) | Use `absorb_parts` to count and consume borrowed fragments. Finish a partial block at a runtime width. |
| [`thin-rust-md5`](../crates/thin-rust-md5/OPTIMIZATIONS.md) | Use `digest` for a whole message and `digest_parts` for borrowed fragments of a legacy record. |
| [`thin-rust-sha1`](../crates/thin-rust-sha1/OPTIMIZATIONS.md) | Use `digest` for one legacy record or `digest_many_into` to select the path once for several. |
| [`thin-rust-sha2`](../crates/thin-rust-sha2/OPTIMIZATIONS.md) | Hash whole messages with `digest_many` or reuse `Sha256Batch` for short multipart input. |
| [`thin-rust-sha3`](../crates/thin-rust-sha3/OPTIMIZATIONS.md) | Use `digest` for a whole message. Reuse storage with `finalize_reset` or `finalize_into_reset`. Keep a SHAKE reader for successive requests. |
| [`thin-rust-crc32`](../crates/thin-rust-crc32/OPTIMIZATIONS.md) | Pass a message that you hold whole to one call of `Crc32::checksum`. Use `Crc32Combiner` for repeated joins of equal-length suffixes. |
| [`thin-rust-zstd`](../crates/thin-rust-zstd/OPTIMIZATIONS.md) | Reuse prepared encoders, decoders and dictionaries. Forward a long stream block by block with `Encoder::write_to`. Inspect frame sizes before allocating. |
| [`thin-rust-deflate`](../crates/thin-rust-deflate/OPTIMIZATIONS.md) | Reuse a `Deflater` with `gzip::append_member` or call `restart` after a raw stream. Use `gzip::GzipIndex` for repeated seeks or `gzip::ChunkEncoder` for parallel writes. |
| [`thin-rust-xxh64`](../crates/thin-rust-xxh64/OPTIMIZATIONS.md) | Use `hash` for a whole slice and `hash_parts` for borrowed fragments. Use `finish_with` for a reusable prefix. |
| [`thin-rust-fnv`](../crates/thin-rust-fnv/OPTIMIZATIONS.md) | Hash a name that the source knows with `fnv1a64` in a constant. Fold borrowed parts or independent suffixes. |
| [`thin-rust-mix`](../crates/thin-rust-mix/OPTIMIZATIONS.md) | Draw with `splitmix64_next`, index the same stream with `splitmix64_at` or fill a slice with `fill_splitmix64`. |
| [`thin-rust-fixed-hash`](../crates/thin-rust-fixed-hash/OPTIMIZATIONS.md) | Give `FixedState` to a map or call `hash_one`, and hash a slice that is the whole key with `hash_terminal`. |
| [`thin-rust-frame`](../crates/thin-rust-frame/OPTIMIZATIONS.md) | Size and feed a digest with `frame_le_len` and `frame_le_with`, submit both pieces with `frame_le_parts`, or check capacity with `frame_le_into`. |
| [`thin-rust-multiset`](../crates/thin-rust-multiset/OPTIMIZATIONS.md) | Use `insert_slice` or `remove_slice` for atomic population changes. Size the preimage before calling `try_sorted_preimage_with` or `try_accounting_preimage_with`. |
| [`thin-rust-ed25519`](../crates/thin-rust-ed25519/OPTIMIZATIONS.md) | Use `sign_parts` and `verify_strict_parts` for separate buffers. Use `VerifyingKey::prepare` to reuse setup under one key. |
| [`thin-rust-aes`](../crates/thin-rust-aes/OPTIMIZATIONS.md) | Reuse a cipher with `new`. For a fresh key per message take `Aes256Gcm::encrypt_once_detached`. CBC encryption is serial. Decrypt whole records together. |
| [`thin-rust-hmac`](../crates/thin-rust-hmac/OPTIMIZATIONS.md) | Keep one `Hmac` for all messages under a key and end each with `finalize_reset`. Ask `pbkdf2` for no more than 32 bytes. |
| [`thin-rust-ecdsa`](../crates/thin-rust-ecdsa/OPTIMIZATIONS.md) | Parse a public key once with `VerifyingKey::from_bytes` or `from_uncompressed` and keep it. Hash a message yourself and use `sign_digest` only where its digest exists already. |
| [`thin-rust-x509`](../crates/thin-rust-x509/OPTIMIZATIONS.md) | Parse a certificate once with `Certificate::parse` and keep it. Give a chain to `read_chain` and store only what the visitor needs. |
| [`thin-rust-regex`](../crates/thin-rust-regex/OPTIMIZATIONS.md) | Compile a pattern once and share it. Ask for `is_match` or `find` where groups do not matter, and reuse `CaptureLocations` where they do. Share `MatchLimits` across bounded searches and replacements. |
| [`thin-rust-stack`](../crates/thin-rust-stack/OPTIMIZATIONS.md) | Call `check_margin` once for each level of a recursion. Run one `on_stack` around a whole pass that needs more stack than the thread has, or one `on_stack_local` where the pass is not `Send`. |
| [`thin-rust-parquet`](../crates/thin-rust-parquet/OPTIMIZATIONS.md) | Refuse a file by its schema before `column`. Take only the columns that are needed. Stop after any part. Mark fields that are never null as `required`, and take the bytes out after each row group. |
| [`thin-rust-par`](../crates/thin-rust-par/OPTIMIZATIONS.md) | Create one `Pool` and run whole phases inside `install`. Set a minimum chunk with `chunk_len_for_threads`, and call short work directly, outside the pool. |
| [`thin-rust-testkit`](../crates/thin-rust-testkit/OPTIMIZATIONS.md) | Compare resident snapshots without allocation. Reuse input with `run_text` and `run_bytes`. Try every two-part split with `check_splits`. Read sequentially with `VerifiedVectors`. Index with `into_compact` for shared field storage or `into_indexed` for a vector per row. Reuse output with `render_into`, `write_hex` and `write_hex_dump`. |
