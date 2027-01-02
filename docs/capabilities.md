<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Crate index

Choose a crate by the operation and storage it requires. Each name links
to its API guide. Follow **Costs** for target differences, memory bounds
and measurements. **Example** runs on native hosts and WebAssembly in
`make wasm`. The [measurement guide](measurements.md) explains how to
measure a caller on each target.

| Crate | Resources and limits in this checkout | Try it |
| --- | --- | --- |
| [`aes`](../crates/thin-rust-aes/README.md) | Use caller storage for GCM and GCM-SIV with a trailing or detached tag. Keep GCM nonces unique per key. CBC takes whole blocks, an explicit IV and authentication by the protocol. No operation allocates. | [Costs](../crates/thin-rust-aes/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-aes/examples/thin-rust-aes-portable.rs) |
| [`alloc-probe`](../crates/thin-rust-alloc-probe/README.md) | Count allocations and resizes across joined workers with `try_measure_process`. A busy ledger refuses the closure. Format the totals outside the window. | [Costs](../crates/thin-rust-alloc-probe/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-alloc-probe/examples/thin-rust-alloc-probe-portable.rs) |
| [`allocation`](../crates/thin-rust-allocation/README.md) | Charge each buffer to a memory account before allocation. Reserve table capacity for a batch or build from sorted unique keys. A limit refusal leaves the account usable. | [Costs](../crates/thin-rust-allocation/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-allocation/examples/thin-rust-allocation-portable.rs) |
| [`args`](../crates/thin-rust-args/README.md) | Prepare a command once. Reuse a parse workspace and borrow its successful results until the next parse. Release retained capacity after large invocations. | [Costs](../crates/thin-rust-args/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-args/examples/thin-rust-args-portable.rs) |
| [`arrow-ipc`](../crates/thin-rust-arrow-ipc/README.md) | The reader reserves one record for each field and one for each array of a batch, both when it reads the schema, and no batch allocates. Every array, text and name borrows from the input, which the caller holds in memory. The writer reserves one record for each field and puts values straight from iterators into the output, which grows by a quarter at a time. | [Costs](../crates/thin-rust-arrow-ipc/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-arrow-ipc/examples/thin-rust-arrow-ipc-portable.rs) |
| [`base64`](../crates/thin-rust-base64/README.md) | No allocation. `Base64Decoder` holds one open group, so the caller reads a text longer than its memory in pieces of any size. A stream offset is a `usize`. | [Costs](../crates/thin-rust-base64/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-base64/examples/thin-rust-base64-portable.rs) |
| [`binary`](../crates/thin-rust-binary/README.md) | The caller supplies one event slot per emitted occurrence. The reader borrows all chunks and declarations, keeps a single cursor and allocates nothing. | [Costs](../crates/thin-rust-binary/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-binary/examples/thin-rust-binary-portable.rs) |
| [`blake3`](../crates/thin-rust-blake3/README.md) | Hash records without heap storage. Use a direct reader for long output or spend one extra block on buffered short reads. The caller supplies workers. | [Costs](../crates/thin-rust-blake3/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-blake3/examples/thin-rust-blake3-portable.rs) |
| [`block`](../crates/thin-rust-block/README.md) | Keep one partial block and a count inline. Feed borrowed fragments through `absorb_parts` and use its wrapping byte count for a length trailer. | [Costs](../crates/thin-rust-block/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-block/examples/thin-rust-block-portable.rs) |
| [`byte-search`](../crates/thin-rust-byte-search/README.md) | Borrow a byte slice to find the first delimiter or member of a reusable byte class. Uses constant working space and allocates nothing. | [Costs](../crates/thin-rust-byte-search/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-byte-search/examples/thin-rust-byte-search-portable.rs) |
| [`cbor`](../crates/thin-rust-cbor/README.md) | Borrow every string from the input. Without maps, storage grows with nesting alone. Map keys take storage under a bound that the caller sets. No nesting grows the call stack, and a declared length reserves nothing. | [Costs](../crates/thin-rust-cbor/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-cbor/examples/thin-rust-cbor-portable.rs) |
| [`cbor-core`](../crates/thin-rust-cbor-core/README.md) | `Fixed<D, K, B, H>` holds arrays inline for each stack and scratch store. Size depth, key records, bytes and hash slots separately. `Kind::Workspace` reports exhausted scratch. `Kind::Output` reports a short destination. | [Costs](../crates/thin-rust-cbor-core/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-cbor-core/examples/thin-rust-cbor-core-portable.rs) |
| [`cbor-derive`](../crates/thin-rust-cbor-derive/README.md) | Expansion runs in the Rust compiler. Generated methods use the caller's wire storage and one local per field. No syntax library or runtime dependency is linked by the macro crate. | [Costs](../crates/thin-rust-cbor-derive/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-cbor-derive/examples/thin-rust-cbor-derive-portable.rs) |
| [`cbor-typed`](../crates/thin-rust-cbor-typed/README.md) | The typed layer uses no allocator. Definite text and byte strings borrow the input. The default helpers inherit the fixed wire storage bounds. | [Costs](../crates/thin-rust-cbor-typed/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-cbor-typed/examples/thin-rust-cbor-typed-portable.rs) |
| [`cddl`](../crates/thin-rust-cddl/README.md) | The schema borrows names and literals and owns bounded expression and field vectors. Limits cap source bytes and total nodes. Paths have at most 32 nodes and each container has at most 64 fields. | [Costs](../crates/thin-rust-cddl/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-cddl/examples/thin-rust-cddl-portable.rs) |
| [`cddl-rust`](../crates/thin-rust-cddl-rust/README.md) | The build tool borrows a compiled schema and writes source to a caller-owned formatter. The model borrows text and byte fields from its encoded input. | [Costs](../crates/thin-rust-cddl-rust/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-cddl-rust/examples/thin-rust-cddl-rust-portable.rs) |
| [`crc32`](../crates/thin-rust-crc32/README.md) | Update one register across fragments without allocation. Combine independent checksums with the exact suffix length. Reuse a 512-byte `Crc32Combiner` for equal-length parts. | [Costs](../crates/thin-rust-crc32/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-crc32/examples/thin-rust-crc32-portable.rs) |
| [`deflate`](../crates/thin-rust-deflate/README.md) | Bound expansion and reuse the decoder window. Pass borrowed output to a fallible sink. Use a gzip index for seeks and a chunk encoder for parallel writes. | [Costs](../crates/thin-rust-deflate/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-deflate/examples/thin-rust-deflate-portable.rs) |
| [`delimited`](../crates/thin-rust-delimited/README.md) | Read CSV or TSV with caller storage and explicit limits. Size a whole field before writing or stream its pieces to a fallible sink. | [Costs](../crates/thin-rust-delimited/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-delimited/examples/thin-rust-delimited-portable.rs) |
| [`ecdsa`](../crates/thin-rust-ecdsa/README.md) | No heap storage is required. Each curve holds 16 KiB of signing table and 4 KiB of verification table. A compact signature takes 64 bytes and a compressed public key 33. Prepare a public key once for repeated checks. | [Costs](../crates/thin-rust-ecdsa/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-ecdsa/examples/thin-rust-ecdsa-portable.rs) |
| [`ed25519`](../crates/thin-rust-ed25519/README.md) | Verify separate buffers without joining them. Prepare a public key once for repeated strict verification. No heap storage is required. | [Costs](../crates/thin-rust-ed25519/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-ed25519/examples/thin-rust-ed25519-portable.rs) |
| [`error`](../crates/thin-rust-error/README.md) | Visit borrowed fields without copying. Use `render_into` for a bounded UTF-8 message that retains the error for inspection even after truncation. | [Costs](../crates/thin-rust-error/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-error/examples/thin-rust-error-portable.rs) |
| [`fixed-hash`](../crates/thin-rust-fixed-hash/README.md) | Build a map for trusted keys with a zero-sized state. Hash a whole byte key with `hash_terminal` without allocating. | [Costs](../crates/thin-rust-fixed-hash/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-fixed-hash/examples/thin-rust-fixed-hash-portable.rs) |
| [`fnv`](../crates/thin-rust-fnv/README.md) | Compute known names at compile time. Fold runtime fragments into an eight-byte state without allocating. Compare names to resolve collisions. | [Costs](../crates/thin-rust-fnv/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-fnv/examples/thin-rust-fnv-portable.rs) |
| [`frame`](../crates/thin-rust-frame/README.md) | Check the length with `frame_le_len`. Write the prefix and field into caller storage or pass them to a sink without joining them. | [Costs](../crates/thin-rust-frame/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-frame/examples/thin-rust-frame-portable.rs) |
| [`gcd`](../crates/thin-rust-gcd/README.md) | No allocation, no state and no table. | [Costs](../crates/thin-rust-gcd/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-gcd/examples/thin-rust-gcd-portable.rs) |
| [`glob`](../crates/thin-rust-glob/README.md) | Compiled patterns and pattern sets, a work allowance on every decision, and a caller-driven file-system walk. | [Costs](../crates/thin-rust-glob/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-glob/examples/thin-rust-glob-portable.rs) |
| [`hex`](../crates/thin-rust-hex/README.md) | Decode fragments into caller storage with `HexDecoder`. A refused chunk leaves state and output intact. Finish to detect a trailing digit. | [Costs](../crates/thin-rust-hex/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-hex/examples/thin-rust-hex-portable.rs) |
| [`hmac`](../crates/thin-rust-hmac/README.md) | Reuse one key with `finalize_reset` and supply the output slice for password derivation. Allow stack space for clearing working state. Neither operation allocates. | [Costs](../crates/thin-rust-hmac/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-hmac/examples/thin-rust-hmac-portable.rs) |
| [`json`](../crates/thin-rust-json/README.md) | Borrow plain strings and numbers. Read each string body as written and decode it once on the caller's account. Bound input, output, depth and scratch storage. Stream strings in parts or split JSON Lines into independent ranges. Reuse the output buffer. | [Costs](../crates/thin-rust-json/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-json/examples/thin-rust-json-portable.rs) |
| [`json-pointer`](../crates/thin-rust-json-pointer/README.md) | No allocation. `Tokens` holds one slice, so a pointer of any length is read without storage. The caller holds the buffer for each name. | [Costs](../crates/thin-rust-json-pointer/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-json-pointer/examples/thin-rust-json-pointer-portable.rs) |
| [`markdown`](../crates/thin-rust-markdown/README.md) | The first pass holds one record for each block and one for each line that a leaf block keeps, in flat lists. The document holds one record for each node, in blocks of 1,024 records. The first block grows as a vector does. Once it is full, a growing document copies no node, and it has room for less than one block of nodes that it does not use. Only the text that differs from the source is copied. It contains no unsafe code. The caller limits the length, the nesting, the definitions and the nodes. | [Costs](../crates/thin-rust-markdown/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-markdown/examples/thin-rust-markdown-portable.rs) |
| [`md5`](../crates/thin-rust-md5/README.md) | Check legacy records with `digest_parts`. Borrow each fragment and keep one partial block without allocating. | [Costs](../crates/thin-rust-md5/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-md5/examples/thin-rust-md5-portable.rs) |
| [`mime`](../crates/thin-rust-mime/README.md) | The reader allocates nothing and contains no unsafe code. It takes the storage for open entities from the caller, one `Open` for each level of nesting. | [Costs](../crates/thin-rust-mime/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-mime/examples/thin-rust-mime-portable.rs) |
| [`mime-transfer`](../crates/thin-rust-mime-transfer/README.md) | Every operation takes caller slices. The crate allocates nothing, keeps no state between calls and contains no unsafe code. | [Costs](../crates/thin-rust-mime-transfer/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-mime-transfer/examples/thin-rust-mime-transfer-portable.rs) |
| [`mix`](../crates/thin-rust-mix/README.md) | Partition one reproducible stream by draw number. Fill caller slices from an eight-byte state without allocation. | [Costs](../crates/thin-rust-mix/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-mix/examples/thin-rust-mix-portable.rs) |
| [`multiset`](../crates/thin-rust-multiset/README.md) | Keep the sum and population in 48 bytes. Check the preimage length before emitting it. A fallible sink can stop after any accepted prefix. | [Costs](../crates/thin-rust-multiset/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-multiset/examples/thin-rust-multiset-portable.rs) |
| [`org`](../crates/thin-rust-org/README.md) | `parse` allocates one record for each event, each open heading and each task word. The list of events can hold its old and its new storage together while it grows. `Reader::visit` allocates no list: it holds a record for each open heading and each task word. No text is copied: each event has a range of the source. The crate contains no unsafe code. The caller limits the bytes of the source, the events, the heading level, the task words and the bytes of a task word, and the crate sets no default. | [Costs](../crates/thin-rust-org/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-org/examples/thin-rust-org-portable.rs) |
| [`par`](../crates/thin-rust-par/README.md) | Create one `Pool` for a process and enter it around each phase, not each call. Keep work that is short beside the caller's own loop. `chunk_len_for_threads` gives the chunk length of a plan, and a plan of one chunk runs on the caller. | [Costs](../crates/thin-rust-par/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-par/examples/thin-rust-par-portable.rs) |
| [`parquet`](../crates/thin-rust-parquet/README.md) | Opening a file reserves the records of the schema, the row groups, the column chunks and the metadata. Reading a column reserves nothing: levels and values are decoded from the input as they are taken, and every name, byte string and text borrows from it. The input is one slice, which the caller holds in memory. Writing holds the levels and values of one column at a time. | [Costs](../crates/thin-rust-parquet/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-parquet/examples/thin-rust-parquet-portable.rs) |
| [`quoted-printable`](../crates/thin-rust-quoted-printable/README.md) | Every operation takes caller slices. The crate allocates nothing, keeps no state between calls and contains no unsafe code. | [Costs](../crates/thin-rust-quoted-printable/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-quoted-printable/examples/thin-rust-quoted-printable-portable.rs) |
| [`regex`](../crates/thin-rust-regex/README.md) | Compile once and reuse capture locations. Bound search work across matches and limit replacement bytes. On refusal the destination retains its original length. | [Costs](../crates/thin-rust-regex/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-regex/examples/thin-rust-regex-portable.rs) |
| [`sha1`](../crates/thin-rust-sha1/README.md) | Check legacy digests with `digest_many_into`. Supply the destination for the batch. The hashers keep partial blocks inline. | [Costs](../crates/thin-rust-sha1/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-sha1/examples/thin-rust-sha1-portable.rs) |
| [`sha2`](../crates/thin-rust-sha2/README.md) | Hash short multipart records with a reusable `Sha256Batch`. Budget just over 8 KiB of inline storage. Single streams need one partial block. | [Costs](../crates/thin-rust-sha2/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-sha2/examples/thin-rust-sha2-portable.rs) |
| [`sha3`](../crates/thin-rust-sha3/README.md) | Reuse inline storage after finalization. Keep one SHAKE reader across short requests and fill the requested slice without allocating. | [Costs](../crates/thin-rust-sha3/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-sha3/examples/thin-rust-sha3-portable.rs) |
| [`stack`](../crates/thin-rust-stack/README.md) | Guard recursion by depth and stack margin. Reserve 128 KiB on native hosts and 64 KiB on WebAssembly. A depth limit also bounds calls on the engine stack. | [Costs](../crates/thin-rust-stack/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-stack/examples/thin-rust-stack-portable.rs) |
| [`testkit`](../crates/thin-rust-testkit/README.md) | Compare every two-part split with `check_splits`. Use short fixtures because replaying the whole input at each split costs quadratic time. Compare resident snapshots without allocation. Reuse input with `Runner::run_text` and `run_bytes`. | [Costs](../crates/thin-rust-testkit/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-testkit/examples/thin-rust-testkit-portable.rs) |
| [`time`](../crates/thin-rust-time/README.md) | No allocation. Each value is a few integers that copy. The caller holds the output buffer, and `Instant::MAX_TEXT_LEN` bytes hold every text. | [Costs](../crates/thin-rust-time/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-time/examples/thin-rust-time-portable.rs) |
| [`toml`](../crates/thin-rust-toml/README.md) | The reader borrows the input. The source text of an event is part of it, and so is `Located::text` unless the source has an escape, which makes a new string. The reader stores the names that the document has defined, a record for each open array or inline table, and the segments of the current header or key. `retained_bytes` bounds the names, although a step that goes over it stores the rest of its key before it fails. `depth` bounds the open containers. `input_bytes` bounds the segments and the decoded strings. The writer appends to a `String` of the caller, up to `output_bytes`. It stores names and open containers under its own `retained_bytes` and `depth`. | [Costs](../crates/thin-rust-toml/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-toml/examples/thin-rust-toml-portable.rs) |
| [`x509`](../crates/thin-rust-x509/README.md) | No allocation. A `Certificate` is a fixed number of slices and small values on the stack, and it borrows from the input. The input is at most 16 KiB for a certificate and 8 certificates for a chain. | [Costs](../crates/thin-rust-x509/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-x509/examples/thin-rust-x509-portable.rs) |
| [`xxh64`](../crates/thin-rust-xxh64/README.md) | Keep a common prefix in an 80-byte state and hash independent suffixes with `finish_with`. A whole slice needs no buffer. | [Costs](../crates/thin-rust-xxh64/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-xxh64/examples/thin-rust-xxh64-portable.rs) |
| [`yaml`](../crates/thin-rust-yaml/README.md) | The writer appends to a `String` of the caller, up to `output` bytes. It borrows each event and keeps none. A `Workspace` holds one byte for each open collection and the anchor names of the current document. The first 16 levels need no heap storage. `depth` bounds the levels and `retained` the anchors. | [Costs](../crates/thin-rust-yaml/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-yaml/examples/thin-rust-yaml-portable.rs) |
| [`zstd`](../crates/thin-rust-zstd/README.md) | Set the window and cumulative output limits. The streaming decoder keeps one window and up to two further blocks of history, partial input and literals. A block holds at most 128 KiB. Frame inspection allocates nothing. | [Costs](../crates/thin-rust-zstd/OPTIMIZATIONS.md) · [Example](../crates/thin-rust-zstd/examples/thin-rust-zstd-portable.rs) |

## Dependencies and distribution

Names omit the prefix `thin-rust-`. Dependencies include direct normal
and build dependencies. A star marks a default feature. Crates with a native
kernel also provide a portable path for WebAssembly. A dash means none.

The [registry snapshot](registry.json) records the newest stable,
non-yanked release found at refresh time, excluding reservations.
The offline check validates the record and regenerates the table. Only
`--refresh` checks archive contents against the registry.
Archive sizes count compressed bytes for that release alone. Measure the
linked size in the final application. Check the workspace version before
using a new operation.

| Crate | Workspace | Dependencies | Features | Native kernel | Release | Archive bytes |
| --- | --- | --- | --- | --- | --- | ---: |
| `aes` | 0.1.2 | `block`, `error` | `std`★ | yes | [0.1.2](https://crates.io/crates/thin-rust-aes/0.1.2) | 83,240 |
| `alloc-probe` | 0.1.4 | — | — | — | [0.1.4](https://crates.io/crates/thin-rust-alloc-probe/0.1.4) | 28,637 |
| `allocation` | 0.1.2 | `error` | `std`★ | yes | [0.1.2](https://crates.io/crates/thin-rust-allocation/0.1.2) | 86,431 |
| `args` | 0.1.3 | `error` | — | — | [0.1.3](https://crates.io/crates/thin-rust-args/0.1.3) | 43,624 |
| `arrow-ipc` | 0.1.0 | `allocation`, `error` | — | — | [0.1.0](https://crates.io/crates/thin-rust-arrow-ipc/0.1.0) | 70,477 |
| `base64` | 0.1.2 | `error` | — | — | [0.1.2](https://crates.io/crates/thin-rust-base64/0.1.2) | 22,921 |
| `binary` | 0.1.0 | — | — | — | [0.1.0](https://crates.io/crates/thin-rust-binary/0.1.0) | 17,981 |
| `blake3` | 0.1.2 | `error`, `hex` | `std`★ | yes | [0.1.2](https://crates.io/crates/thin-rust-blake3/0.1.2) | 74,813 |
| `block` | 0.1.4 | — | — | — | [0.1.4](https://crates.io/crates/thin-rust-block/0.1.4) | 17,916 |
| `byte-search` | 0.1.1 | — | — | — | [0.1.1](https://crates.io/crates/thin-rust-byte-search/0.1.1) | 16,551 |
| `cbor` | 0.1.0 | `cbor-core` | — | — | — | — |
| `cbor-core` | 0.1.0 | `error` | — | — | [0.1.0](https://crates.io/crates/thin-rust-cbor-core/0.1.0) | 48,422 |
| `cbor-derive` | 0.1.0 | — | — | — | — | — |
| `cbor-typed` | 0.1.0 | `cbor-core` | — | — | — | — |
| `cddl` | 0.1.0 | `cbor-core` | — | — | — | — |
| `cddl-rust` | 0.1.0 | `cddl` | — | — | — | — |
| `crc32` | 0.1.4 | — | `std`★ | yes | [0.1.4](https://crates.io/crates/thin-rust-crc32/0.1.4) | 32,544 |
| `deflate` | 0.1.6 | `crc32`, `error` | `std`★ | yes | [0.1.6](https://crates.io/crates/thin-rust-deflate/0.1.6) | 112,364 |
| `delimited` | 0.1.3 | `byte-search`, `error` | — | — | [0.1.3](https://crates.io/crates/thin-rust-delimited/0.1.3) | 42,963 |
| `ecdsa` | 0.1.0 | `error`, `hmac`, `sha2`, `stack` | `std`★ | — | [0.1.0](https://crates.io/crates/thin-rust-ecdsa/0.1.0) | 46,234 |
| `ed25519` | 0.1.3 | `block`, `error`, `hex`, `sha2` | `std`★ | — | [0.1.3](https://crates.io/crates/thin-rust-ed25519/0.1.3) | 57,669 |
| `error` | 0.1.5 | — | `std`★ | — | [0.1.5](https://crates.io/crates/thin-rust-error/0.1.5) | 41,492 |
| `fixed-hash` | 0.1.1 | `mix` | `std`★ | yes | [0.1.1](https://crates.io/crates/thin-rust-fixed-hash/0.1.1) | 93,448 |
| `fnv` | 0.1.2 | — | — | — | [0.1.2](https://crates.io/crates/thin-rust-fnv/0.1.2) | 17,587 |
| `frame` | 0.1.3 | — | `std`★ | — | [0.1.3](https://crates.io/crates/thin-rust-frame/0.1.3) | 26,812 |
| `gcd` | 0.1.0 | — | — | — | [0.1.0](https://crates.io/crates/thin-rust-gcd/0.1.0) | 14,480 |
| `glob` | 0.1.0 | `allocation`, `error` | `std`★ | — | [0.1.0](https://crates.io/crates/thin-rust-glob/0.1.0) | 38,210 |
| `hex` | 0.1.4 | `error` | `std`★ | yes | [0.1.4](https://crates.io/crates/thin-rust-hex/0.1.4) | 44,121 |
| `hmac` | 0.1.2 | `error`, `sha2`, `stack` | `std`★ | — | [0.1.2](https://crates.io/crates/thin-rust-hmac/0.1.2) | 30,873 |
| `json` | 0.1.5 | `allocation`, `byte-search`, `error`, `hex` | `std` | — | [0.1.5](https://crates.io/crates/thin-rust-json/0.1.5) | 64,429 |
| `json-pointer` | 0.1.0 | `error` | — | — | [0.1.0](https://crates.io/crates/thin-rust-json-pointer/0.1.0) | 18,722 |
| `markdown` | 0.1.2 | `byte-search`, `error`, `regex` | — | — | [0.1.2](https://crates.io/crates/thin-rust-markdown/0.1.2) | 81,691 |
| `md5` | 0.1.3 | `block` | — | — | [0.1.3](https://crates.io/crates/thin-rust-md5/0.1.3) | 22,083 |
| `mime` | 0.1.0 | `byte-search`, `error` | — | — | [0.1.0](https://crates.io/crates/thin-rust-mime/0.1.0) | 26,854 |
| `mime-transfer` | 0.1.1 | `base64`, `error`, `hex` | — | — | [0.1.1](https://crates.io/crates/thin-rust-mime-transfer/0.1.1) | 21,758 |
| `mix` | 0.1.2 | — | — | — | [0.1.2](https://crates.io/crates/thin-rust-mix/0.1.2) | 20,268 |
| `multiset` | 0.1.3 | `error`, `frame` | — | — | [0.1.3](https://crates.io/crates/thin-rust-multiset/0.1.3) | 28,372 |
| `org` | 0.1.0 | `byte-search`, `error`, `regex` | — | — | [0.1.0](https://crates.io/crates/thin-rust-org/0.1.0) | 42,451 |
| `par` | 0.1.0 | `error` | — | yes | — | — |
| `parquet` | 0.1.0 | `allocation`, `base64`, `error` | — | — | [0.1.0](https://crates.io/crates/thin-rust-parquet/0.1.0) | 87,017 |
| `quoted-printable` | 0.1.1 | `error`, `hex` | — | — | [0.1.1](https://crates.io/crates/thin-rust-quoted-printable/0.1.1) | 17,489 |
| `regex` | 0.1.3 | `error`, `hex` | `std`★ | — | [0.1.3](https://crates.io/crates/thin-rust-regex/0.1.3) | 264,750 |
| `sha1` | 0.1.2 | `block` | `std`★ | yes | [0.1.2](https://crates.io/crates/thin-rust-sha1/0.1.2) | 28,331 |
| `sha2` | 0.1.3 | `block` | `std`★ | yes | [0.1.3](https://crates.io/crates/thin-rust-sha2/0.1.3) | 53,270 |
| `sha3` | 0.1.2 | `block` | — | — | [0.1.2](https://crates.io/crates/thin-rust-sha3/0.1.2) | 38,055 |
| `stack` | 0.1.3 | `error` | `std`★ | yes | [0.1.2](https://crates.io/crates/thin-rust-stack/0.1.2) | 54,901 |
| `testkit` | 0.1.6 | `byte-search`, `error`, `fnv`, `hex`, `json`, `mix`, `regex`, `sha2` | `regex` | — | [0.1.6](https://crates.io/crates/thin-rust-testkit/0.1.6) | 196,815 |
| `time` | 0.1.0 | `error` | — | — | [0.1.0](https://crates.io/crates/thin-rust-time/0.1.0) | 24,045 |
| `toml` | 0.1.1 | `byte-search`, `error`, `hex`, `time` | — | — | [0.1.1](https://crates.io/crates/thin-rust-toml/0.1.1) | 68,681 |
| `x509` | 0.1.0 | `error` | — | — | [0.1.0](https://crates.io/crates/thin-rust-x509/0.1.0) | 48,237 |
| `xxh64` | 0.1.2 | — | — | — | [0.1.2](https://crates.io/crates/thin-rust-xxh64/0.1.2) | 23,343 |
| `yaml` | 0.1.0 | `allocation`, `byte-search`, `error`, `hex` | — | — | — | — |
| `zstd` | 0.1.2 | `error`, `xxh64` | `std`★ | yes | [0.1.2](https://crates.io/crates/thin-rust-zstd/0.1.2) | 64,609 |
