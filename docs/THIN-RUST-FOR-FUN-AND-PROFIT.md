<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust for fun and profit

This guide says what each thin-rust crate is for and what else it is good
for. Every crate under `crates/` has exactly one entry under
[Crates](#crates), and `make policy` fails a crate without one.

## What thin-rust is

thin-rust is a family of small Rust libraries for native hosts and
WebAssembly. Each crate does one job, depends only on the Rust toolchain
libraries and the thin-rust crates its work requires, and behaves the same
for every caller: a Cargo feature at most adds the items that need the
standard library. Files, clocks, entropy and threads stay with the host.

The crates began inside larger projects. The interesting uses are often
the ones those projects never had: the same parser in a browser, the same
error protocol in a firmware log, the same digest in a build script.

## Choose a crate from your problem

| Your problem | Start with |
| --- | --- |
| Prove that an operation allocates nothing, or stays under a memory budget | [`thin-rust-alloc-probe`](#thin-rust-alloc-probe) |
| Hold a computation under a memory limit and get an error at the limit | [`thin-rust-allocation`](#thin-rust-allocation) |
| Report a failure whose fields a caller can read without parsing a message | [`thin-rust-error`](#thin-rust-error) |
| Parse a command line and print its help from one declaration | [`thin-rust-args`](#thin-rust-args) |
| Read counted fields and follow relative offsets across chunks | [`thin-rust-binary`](#thin-rust-binary) |
| Find the first delimiter or member of a byte class | [`thin-rust-byte-search`](#thin-rust-byte-search) |
| Recover CSV or TSV exactly, or split lines with their endings intact | [`thin-rust-delimited`](#thin-rust-delimited) |
| Stream JSON or JSON Lines and compare structured output | [`thin-rust-json`](#thin-rust-json) |
| Read a TOML file with the place of every key and value, or write one | [`thin-rust-toml`](#thin-rust-toml) |
| Write YAML in which every string reads back as a string | [`thin-rust-yaml`](#thin-rust-yaml) |
| Render bytes as hexadecimal digits, or read them back strictly | [`thin-rust-hex`](#thin-rust-hex) |
| Write bytes as base64 text, or read them back strictly | [`thin-rust-base64`](#thin-rust-base64) |
| Write or read a quoted-printable message body | [`thin-rust-quoted-printable`](#thin-rust-quoted-printable) |
| Write or read a Base64 message body or an encoded word in a header | [`thin-rust-mime-transfer`](#thin-rust-mime-transfer) |
| List the parts and header fields of a MIME message | [`thin-rust-mime`](#thin-rust-mime) |
| Read the structure of a Markdown document, with the source of each part | [`thin-rust-markdown`](#thin-rust-markdown) |
| Read the structure of an Org document, with the source of each part | [`thin-rust-org`](#thin-rust-org) |
| Read or write a JSON Pointer path to one value in a document | [`thin-rust-json-pointer`](#thin-rust-json-pointer) |
| Validate CBOR in fixed storage | [`thin-rust-cbor-core`](#thin-rust-cbor-core) |
| Borrow checked CBOR fields | [`thin-rust-cbor-typed`](#thin-rust-cbor-typed) |
| Derive codecs with explicit wire labels | [`thin-rust-cbor-derive`](#thin-rust-cbor-derive) |
| Validate records against compiled CDDL | [`thin-rust-cddl`](#thin-rust-cddl) |
| Generate a typed Rust record from CDDL | [`thin-rust-cddl-rust`](#thin-rust-cddl-rust) |
| Read or write an Arrow IPC stream under limits | [`thin-rust-arrow-ipc`](#thin-rust-arrow-ipc) |
| Read or write a Parquet file under limits | [`thin-rust-parquet`](#thin-rust-parquet) |
| Read CBOR strictly, or write the one deterministic encoding of a value | [`thin-rust-cbor`](#thin-rust-cbor) |
| Read or write an RFC 3339 timestamp, or count calendar days | [`thin-rust-time`](#thin-rust-time) |
| Find the greatest common divisor of two unsigned integers | [`thin-rust-gcd`](#thin-rust-gcd) |
| Match file paths or names against glob patterns, with a bounded work allowance | [`thin-rust-glob`](#thin-rust-glob) |
| Name content by its hash, authenticate it under a key, or derive keys | [`thin-rust-blake3`](#thin-rust-blake3) |
| Buffer and pad the blocks of a hash function | [`thin-rust-block`](#thin-rust-block) |
| Read or write a format that names MD5 | [`thin-rust-md5`](#thin-rust-md5) |
| Read or write a format that names SHA-1 | [`thin-rust-sha1`](#thin-rust-sha1) |
| Hash bytes with SHA-224, SHA-256, SHA-384 or SHA-512 | [`thin-rust-sha2`](#thin-rust-sha2) |
| Hash bytes with SHA-3, or derive output of any length with SHAKE | [`thin-rust-sha3`](#thin-rust-sha3) |
| Find accidental damage in data, or write the checksum of gzip, zip or PNG | [`thin-rust-crc32`](#thin-rust-crc32) |
| Compress data, or decompress a gzip file under a limit | [`thin-rust-deflate`](#thin-rust-deflate) |
| Compress Zstandard streams or train a dictionary for short records | [`thin-rust-zstd`](#thin-rust-zstd) |
| Check a Zstandard frame or a Parquet Bloom filter, or find accidental damage in bytes | [`thin-rust-xxh64`](#thin-rust-xxh64) |
| Give a short text a stable 64-bit name, also at compile time | [`thin-rust-fnv`](#thin-rust-fnv) |
| Make test data that a seed makes again, or spread the bits of a key | [`thin-rust-mix`](#thin-rust-mix) |
| Use a map or a set whose behavior no random seed changes | [`thin-rust-fixed-hash`](#thin-rust-fixed-hash) |
| Hash or send several fields without a doubt about where one ends | [`thin-rust-frame`](#thin-rust-frame) |
| Compare two sets of rows that change all the time, in any order | [`thin-rust-multiset`](#thin-rust-multiset) |
| Sign bytes and check signatures, or agree on a secret with another party | [`thin-rust-ed25519`](#thin-rust-ed25519) |
| Encrypt a buffer in place and refuse it if anyone changed it | [`thin-rust-aes`](#thin-rust-aes) |
| Read the key, names, validity and signed bytes of an X.509 certificate | [`thin-rust-x509`](#thin-rust-x509) |
| Find, take apart or replace text by a pattern that a user may supply | [`thin-rust-regex`](#thin-rust-regex) |
| Refuse input that nests too deeply before the stack overflows | [`thin-rust-stack`](#thin-rust-stack) |
| Share a computation among threads and keep the result of a plain loop | [`thin-rust-par`](#thin-rust-par) |
| Test a crate, natively and on WebAssembly, without an outside package | [`thin-rust-testkit`](#thin-rust-testkit) |

## Crates

An entry uses the package name in code formatting as its heading and
states, in order: **What it is**, **Why use it**, **Where it came from**,
**Alternative uses**, **Pairs with** and **Performance page**. Alternative
uses name the public items a use relies on and what the caller supplies.
State whether a listed use was compiled and run.

### `thin-rust-alloc-probe`

**What it is.** A counting global allocator with a per-thread and a
whole-process measurement window. A `Measurement` reports allocation count,
requested bytes, retained bytes and peak working bytes separately.

**Why use it.** An allocation claim becomes a test assertion. The crate has
no dependency and a binary opts in by registering the allocator, so it
costs nothing where it is not used.

**Where it came from.** PurRDF's `purrdf-alloc-probe`, where it backs every
"allocates nothing" and peak-memory claim in that workspace.

**Alternative uses.** None of these was compiled or run for this guide.

- Fail a pull request that adds an allocation to a hot path: open a
  `CurrentThreadWindow` around the call in a test and assert on
  `Measurement::allocations`. The caller supplies the workload.
- Size a memory limit for a service or a WebAssembly module: run a
  representative request inside `WholeProcessWindow::metered` and read
  `peak_working_bytes`.
- Find a leak between two points of a long-running job: compare
  `retained_bytes` from two `sample` calls on one open window.
- Compare `close_detailed().reallocations` for a growing `Vec` with and
  without `with_capacity`. Use `measure_process` to store the totals without
  rendering them.

**Pairs with.** Any crate with an allocation contract, as a development
dependency of its tests.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-alloc-probe/OPTIMIZATIONS.md)

### `thin-rust-allocation`

**What it is.** Accounts for memory. A vector, a string, a box, a heap, an ordered table,
a shared owner or a shared buffer is charged to an account before it is allocated, and a
refusal is a typed error.

**Why use it.** A limit on memory holds before the memory is taken, not after. A refused
growth leaves the original buffer as it was, so a caller can report the refusal and go
on. The ordered table keeps its nodes in one charged array, which no map of the standard
library offers. Build it in linear time with `OrderedTable::from_sorted`
when the keys arrive in strictly increasing order. The crate can do without the standard library. Its base path is safe
code, and one kernel module makes a shared owner or a box in one allocation on native
hosts.

**Where it came from.** PurRDF's `purrdf-lex`, where the parsers, compilers and
evaluators of that workspace charge their buffers with it.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Fill a cache up to a fixed size: put an `OrderedTable` under a `Ceiling`. When `insert`
  is refused, remove an entry and insert again, which reuses its slot.
- Bound the memory of one request of a server: implement `Admission` on a counter that
  all requests share. The caller supplies the counter and its limit.
- Stop a long copy when a user cancels: answer true in `Admission::progress_enabled` and
  refuse in `Admission::checkpoint`. The caller supplies the flag.
- Learn how much memory a computation needs: record the greatest total that
  `Admission::resize` receives, and set the limit from it.
- Give each worker one destination of a common array: `SharedBuffer` lets the sole
  handle of a destination write it and any handle read it. The caller sends the handles.

**Pairs with.** `thin-rust-alloc-probe`, which measures what the allocator is asked for,
and `thin-rust-error`, which reads the fields of a refusal.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-allocation/OPTIMIZATIONS.md)

### `thin-rust-error`

**What it is.** A visitor protocol for errors. A producer reports a stable
code and typed fields, lists, records and causes. A consumer reads them as
borrows of the original error, and can skip a nested value, stop or fail.

**Why use it.** A caller branches on a code and a field, not on the words
of a message. One error serves a terminal, a log, a wire format and a host
that prints nothing, and inspection allocates nothing. `error_visit!`
fails the build when its pattern omits a variant or field. Use
`render_into` to pair a bounded UTF-8 message with the full error.

**Where it came from.** The error inspection module of PurRDF's
`purrdf-hash`, through which the crates of that workspace report their
failures, and the conversion macro of `purrdf-lex`. Skipping, stopping and
visitor failure were added here.

**Alternative uses.** The first was compiled and run as the crate's
portable example. The others were not compiled or run for this guide.

- Find one field without reading the rest: implement `ControlledVisitor`,
  return `Flow::Stop` at the field and call `inspect`.
- Serialize an error to JSON, CBOR or a log record without a derive: an
  `ErrorVisitor` maps each `ErrorValue` kind to the format's own type. The
  caller supplies the writer.
- Translate messages outside the library: key a message catalog on the
  code from `ErrorVisitor::variant` and fill it from the named fields.
- Carry a typed cause through `Read` and `Write`: wrap it with `io_error`
  and recover its fields from `IoFailure::native_cause`.
- Assert on a failure in a test by code and field value, so that a change
  of wording does not break the test.

**Pairs with.** `thin-rust-alloc-probe`, to assert that a visitor
allocates nothing.

Use `visit_record` for expensive fields that can be skipped together.
The next sibling still reaches a visitor that skips the record.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-error/OPTIMIZATIONS.md)

### `thin-rust-args`

**What it is.** A command-line parser driven by one declaration. The
declaration gives the parse, the help text, the version line and the usage
refusals. It takes the arguments as a slice and touches nothing else.

**Why use it.** The command tree is data, so help and refusals cannot
drift from what the parser accepts. A refusal is a typed value with its
fields, which a caller can render, translate or test. The crate brings one
dependency and no procedural macro.

**Where it came from.** PurRDF's `purrdf-args`, which parses the `purrdf`
command tree.

**Alternative uses.** The first was compiled and run as the crate's
portable example. The others were not compiled or run for this guide.

- Parse arguments that never came from a process: build the `OsString`
  slice in memory and prepare the declaration. Use `parse` for an owned
  tree or `parse_borrowed` while the arguments stay alive. For repeated
  invocations, keep a `PreparedSpec::workspace` and borrow each result
  until the next parse.
- Parse the commands of a chat bot, a shell inside an application or a
  configuration line. The caller splits the line into tokens.
- Generate documentation for a command tree by walking a `Spec` and its
  `Variant`s.
- Check a command-line interface in a test by comparing `Outcome::Help`
  text and `UsageKind` values, with no process started.

**Pairs with.** `thin-rust-error`, whose visitor reads the fields of a
refusal.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-args/OPTIMIZATIONS.md)

### `thin-rust-binary`

**What it is.** A reader for dependent binary fields. Each occurrence
has a declaration index, a repetition index, a bit offset and a width.

**Why use it.** Follow a displacement or read a counted table without
joining the chunks. The caller supplies the event slots, a work allowance
and a cancellation check. The reader checks each run before reading it.

**Where it came from.** Original Rust for counted tables and backward
references in binary layouts. The
[portable example](../crates/thin-rust-binary/examples/thin-rust-binary-portable.rs)
reads an eight-byte displacement on native hosts and WebAssembly.

**Alternative uses.** All three uses compiled and ran in the native
[layout tests](../crates/thin-rust-binary/tests/layout.rs). Pass the input
chunks, fields, `Event` buffer, work allowance and stop callback to `execute`.

- Match a marker with `Field::once` and `Kind::Exact`. Supply a bit
  offset divisible by eight and the expected bytes. The portable example
  also ran this check on WebAssembly.
- Extract a packed integer with `Field::once` and `Kind::Unsigned`. Supply
  the starting bit, width and `Order`. The tests read across a chunk
  boundary in both orders.
- Check that a conditional region fits by giving a `Field` a starting
  bit, a `Kind::Region` width in bits and a `Guard`. Supply the `Id` of an
  earlier integer, a mask and the expected masked value. The tests cover
  both taking and skipping the region.

**Pairs with.** Use [`thin-rust-cbor-core`](#thin-rust-cbor-core) to read
a CBOR item in a region once its extent is known.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-binary/OPTIMIZATIONS.md)

### `thin-rust-byte-search`

**What it is.** A first-match search for one byte, either of two bytes, or
a member of a byte class.

**Why use it.** A caller takes only `core` and passes a borrowed slice.
The answer is relative to that slice and the search uses no allocation.

**Where it came from.** The line-framing calls in Isotrip supply the
single-byte and two-byte requirements. The crate implements those operations
and byte-class search in original Rust.

**Alternative uses.** Use `find_byte2_or_below` to check two delimiters
and a control range in one pass. Use `find_byte_in` to locate the first byte that
belongs to a caller's delimiter set. The caller supplies a table of
members and the input slice. The portable example compiles and runs on
native hosts and WebAssembly.

**Pairs with.** Use [`thin-rust-delimited`](#thin-rust-delimited) to parse
records whose separators depend on field quoting.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-byte-search/OPTIMIZATIONS.md)

### `thin-rust-delimited`

**What it is.** A reader and writer of delimited UTF-8 records and a
separate iterator over plain lines. The caller supplies the buffers,
grammar and limits.

**Why use it.** A bare empty field and two enclosing quotes can mean
different things in a table. Each field gives its original spelling,
byte range, decoded value and following separator. The writer can
reproduce those choices and refuse an ambiguous spelling. `StreamReader`
joins a split field in caller storage. `FragmentReader` lends a field of any
length in pieces from fixed storage, and `Prepared::try_emit` sends the pieces
of a field to a fallible destination.

**Where it came from.** The field scanner and quoting rules come from
`isotrip-columnar`. The line ranges, mark check and line classification
come from `isotrip-octets`. Typed values and recovery decisions stay in
Isotrip.

**Alternative uses.** The portable example runs the first case. The
remaining cases illustrate other uses.

- Replay a CSV or TSV file with mixed line endings and an unterminated
  last record in a fixed buffer.
- Mark the span of an invalid value in an editor with `Field::range`.
- Check a log for a common record width without keeping its records.
- Build a line index with `lines`, retaining the byte order mark and CR.
- Size an outgoing record one field at a time with `Writer::prepare`.

**Pairs with.** `thin-rust-error` exposes the byte offset and the required
buffer length to a diagnostic visitor.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-delimited/OPTIMIZATIONS.md)

### `thin-rust-json`

**What it is.** A JSON event reader and writer with bounded formatting
and a comparison that gives the first differing JSON Pointer.

**Why use it.** A report can keep array order, repeated names and exact
number spellings. Choose ordered output for a stable rendering, sort
object keys when order carries no meaning or keep the original bytes.

**Where it came from.** The grammar follows RFC 8259. RFC 6901 defines
the path notation. The parser, writer and comparison are original.

**Alternative uses.** Select fields or read batches with `Reader`.
Use `StreamReader` for arbitrary chunks and `FragmentReader` for keys
or strings larger than memory. Split complete JSON Lines buffers with
`JsonLines::partitions` or enable `std` for scoped native workers.
Reuse a `Formatter` to produce compact lines or reject duplicate names.
Drain a `Writer` to bound ordered output. Sorting holds open objects.

**Pairs with.** `thin-rust-testkit` compares JSON against an inline
expectation or a file.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-json/OPTIMIZATIONS.md)

### `thin-rust-toml`

**What it is.** A reader that turns a TOML 1.1 document into events, and a writer
that turns events into a document with one fixed layout. Two helpers spell plain
text as a string or a key.

**Why use it.** A program that reports on a configuration file needs to say where
each key and value stands, and a value tree has lost that. Here each event has a
byte range, and each fault a line and a column. Keys that are defined twice are
found without a tree of the caller. Numbers and dates keep their spelling.

**Where it came from.** Written for thin-rust from the TOML 1.1 specification and
its grammar, with the dates of RFC 3339.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Give all configuration files of a project the same spacing: send each event of a
  `Reader` to a `Writer`. Comments stay, and blank lines go.
- Change one value in place: find its `Scalar`, and replace the bytes of its range
  in the original text. All other bytes stay as they were.
- Check a file before a deployment: read to the end and print the place of the error.
- Read a directory of small files: pass one `ReadScratch` from `Reader::into_scratch` to the
  next `Reader::new_in`.

**Pairs with.** `thin-rust-time`, to turn the source text of a date or of a
date-time with an offset into a value. It refuses three forms that this reader
accepts: a time without seconds, a fraction of more than nine digits, and a
second of 60 at any time other than 23:59:60 UTC.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-toml/OPTIMIZATIONS.md)

### `thin-rust-yaml`

**What it is.** A writer that turns events into YAML 1.2 documents, in block or flow
layout. It has no reader.

**Why use it.** A plain `no`, `1e3` or `2026-01-02` in YAML is a Boolean, a number or a
date for one reader and a string for another. Here the caller says which scalars are
text, and the writer puts quotes where a reader of either version would take something
else. Text with two dots, such as `1.2.3`, stays plain.
It keeps no tree, and a refusal leaves the output string as it was.

**Where it came from.** Written for thin-rust from the YAML 1.2.2 specification and the
type pages of YAML 1.1. Where those leave a choice, its bytes follow outputs of the
PurRDF writer, and its quotes follow three readers. All four ran as black boxes.

**Alternative uses.** The first was compiled and run as the crate's portable example. The
others were not compiled or run for this guide.

- Write several documents to one stream: send a start and an end for each. The writer adds
  the `---` between them.
- Write a configuration file with blocks of script text: a string with line breaks
  becomes a literal after `|`, with its lines as they are.
- Write a value once and refer to it: give the first node an anchor, and send
  `Event::Alias` for the others.
- Write one line for a log: ask for `Layout::Flow` at the root.

**Pairs with.** `thin-rust-json`, whose reader gives events of the same shape. The README
of this crate states which YAML event each JSON event becomes.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-yaml/OPTIMIZATIONS.md)

### `thin-rust-hex`

**What it is.** A strict hexadecimal codec. It renders bytes as lowercase
or uppercase digits, reads either case or canonical lowercase alone, reads
single digits and holds a 32-byte digest as a value.

**Why use it.** Rendering and reading in a caller's buffer allocate nothing
and need only `core`. A refusal names the offset of the fault, and a refused
read leaves the output untouched. Vector instructions serve long inputs, and
the portable path gives the same bytes everywhere.

**Where it came from.** The hexadecimal module of PurRDF's `purrdf-hash`,
which renders and reads the content addresses of that workspace. The form
without the standard library and the offset of every refusal were added here.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Print a digest on a device without an allocator: wrap it in `Digest32` or
  `Lower` and write it to any `core::fmt::Write`. The caller supplies the
  writer.
- Write percent escapes and `\u` escapes: `byte_digits_upper` gives the two
  digits of one byte and `Upper` renders a run of bytes, and `nibble` and
  `parse_u32` read them back.
- Keep one spelling for each key: read it with `decode_canonical_to_slice`,
  so that an uppercase copy of the same identity is refused.
- Point at the fault in a pasted key: use `HexError::offset` to place a
  marker under the text.
- Teach what a vector instruction gains: time one input on each path of
  `HexBackend::all_available`.

**Pairs with.** `thin-rust-error`, whose visitor reads the code and the
fields of a refusal.

Feed a parser from `decoded_bytes`. Compact a disposable input with
`decode_in_place` when a separate destination would cost too much.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-hex/OPTIMIZATIONS.md)

### `thin-rust-json-pointer`

**What it is.** JSON Pointer as RFC 6901 defines it: validation of a pointer,
its reference tokens, and escaping and unescaping of one token.

**Why use it.** Reading and writing use buffers that the caller owns and need
only `core`. A refused pointer yields no token, and each refusal names the byte
offset of the fault.

**Where it came from.** Written for thin-rust from RFC 6901.

**Alternative uses.** The first is the crate's portable example. The others
were not compiled or run for this guide.

- Find the field a validation error names: take the offset of the refusal and
  count the tokens before it.
- Check a configuration path before a lookup: `validate` refuses a path that
  lacks its leading slash.

**Pairs with.** `thin-rust-error`, whose visitor reads the code and the fields
of a refusal.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-json-pointer/OPTIMIZATIONS.md)

### `thin-rust-arrow-ipc`

**What it is.** A reader and a writer of Arrow IPC streams by the Arrow columnar format
1.5. The reader gives the schema, then one record batch at a time as arrays that borrow
from the input. The writer appends batches to a vector from iterators.

**Why use it.** A table from another program comes with its types, and the caller can
refuse it by its schema before any value is read. The caller sets each limit, so a
hostile stream cannot make it reserve or work beyond them. The reader
reserves memory twice for a whole stream. The writer collects no column, and the same
values always give the same bytes. The crate contains no unsafe code and runs in
WebAssembly.

**Where it came from.** Written for this project from the Arrow columnar format, its two
schema files and the description of the FlatBuffers layout.

**Alternative uses.** They were not compiled or run for this guide.

- Print the columns of a stream that you did not write: `StreamReader::schema`.
- Compare the Arrow schema that a Parquet file carries with its columns: `read_schema`.
- Hand a table to a data frame library without a file: `StreamWriter`.
- Total a decimal column exactly: `Values::I128`, with the scale from the field.

**Pairs with.** `thin-rust-base64`, which decodes the Arrow schema in the metadata of a
Parquet file, and `thin-rust-delimited`, which writes the columns as CSV.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-arrow-ipc/OPTIMIZATIONS.md)

### `thin-rust-parquet`

**What it is.** A reader and writer of Parquet files by the Parquet format 2.10.0. It gives
the schema from the footer, then one column of one row group at a time as values, nulls and
ends of lists. It writes a file from the same parts.

**Why use it.** A file from another program comes with its types, and the caller can
refuse it by its schema before any page is read. The caller sets each limit, so a
hostile file cannot make it reserve or work beyond them. Reading a column reserves
nothing. It contains no unsafe code and runs in WebAssembly. It reads and writes
uncompressed plain pages.

**Where it came from.** Written for this project from the Parquet format, its definition
file and the compact protocol of Apache Thrift.

**Alternative uses.** They were not compiled or run for this guide.

- Print the columns of a file that you did not write: `ParquetFile::schema`.
- Count the rows without reading a page: `ParquetFile::rows`.
- Total a decimal column exactly from its stored integers, with the scale from the type.
- Keep only some row groups of a file: pass the parts of each to
  `ParquetWriter::row_group`.

**Pairs with.** `thin-rust-arrow-ipc`, whose `read_schema` reads the bytes that
`ParquetFile::arrow_schema` gives, and `thin-rust-delimited`, which writes the columns as
CSV.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-parquet/OPTIMIZATIONS.md)

### `thin-rust-cbor`

**What it is.** CBOR as RFC 8949 defines it, one data item as a sequence of
events: a reader, a writer and the deterministic encoding of section 4.2.1.

**Why use it.** The reader borrows every string and refuses repeated keys by
value, also where their encodings differ. The writer sorts and reduces events
in any order to one encoding. Each refusal names its cause and byte offset.

**Where it came from.** Written for thin-rust from RFC 8949 and a contract of
its behavior.

**Alternative uses.** The first is the crate's portable example. The others
were not compiled or run for this guide.

- Give a record a stable digest: write its events with
  `Profile::Deterministic` and hash the bytes.
- Forward an item that another program must judge: read it with
  `Profile::Structural` and take the verdict from `Reader::validity`.
- Repeat a stored encoding byte for byte: pass the width of each `Located`
  event to `Writer::event_as`.

**Pairs with.** `thin-rust-error`, whose visitor reads the code and the offset
of a refusal, and `thin-rust-sha2` for a digest of the encoding.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-cbor/OPTIMIZATIONS.md)

### `thin-rust-cbor-core`

Validate CBOR in fixed storage. Use `Reader::<Fixed>::new` and `Writer::<Fixed>::new` for complete items. `Sequence` validates RFC 8742 records split across reads. `Fragments` streams one definite or chunked byte or text string with a nine-byte head buffer and four bytes of Unicode carry.

Fixed arrays occupy space even on scalar input. Large limits can exceed a small stack. A split record can require a larger byte store than the same record delivered whole.

Run the [portable example](../crates/thin-rust-cbor-core/examples/thin-rust-cbor-core-portable.rs).
See [OPTIMIZATIONS](../crates/thin-rust-cbor-core/OPTIMIZATIONS.md) for storage bounds.

### `thin-rust-cbor-typed`

Borrow checked CBOR fields. `from_slice` and `to_slice` use the default `Fixed` storage. Implement `Decode` and `Encode` to work with any wire storage. Decode a tagged RFC 8746 byte string with `TypedArray` and read one element with `bits`.

Borrowed strings require definite lengths. Fixed array decoding requires a definite element count and a default element value. Raw numeric bits retain NaN payloads.

Run the [portable example](../crates/thin-rust-cbor-typed/examples/thin-rust-cbor-typed-portable.rs).
See [OPTIMIZATIONS](../crates/thin-rust-cbor-typed/OPTIMIZATIONS.md) for storage bounds.

### `thin-rust-cbor-derive`

Derive codecs with explicit wire labels. Add `#[derive(Encode, Decode)]` and select `#[cbor(array)]` for named fields in declaration order, `#[cbor(map)]` for named fields with integer labels or `#[cbor(index)]` for a unit enum. Mark each map field or variant with `#[cbor(1)]` using its own unsigned decimal label. Use the package name `thin_rust_cbor_typed` in the consuming crate.

Arrays and maps have definite lengths and require every declared field. The derive refuses generic parameters other than one lifetime. Changing an array field position changes its meaning.

Run the [portable example](../crates/thin-rust-cbor-derive/examples/thin-rust-cbor-derive-portable.rs).
See [OPTIMIZATIONS](../crates/thin-rust-cbor-derive/OPTIMIZATIONS.md) for storage bounds.

### `thin-rust-cddl`

Validate records against compiled CDDL. Compile once with `Schema::compile`. Call `Schema::validate` with a rule name and wire storage for each record. The supported subset of RFC 8610 with RFC 9682 grammar corrections uses definitions in dependency order, decimal integers, inclusive ranges, literal unescaped text, `uint`, `nint`, `int`, `bool`, `true`, `false`, `nil`, `null`, `float`, `tstr` and `bstr`. Apply `.size` to strings or unsigned integers. Use the number sign followed by `6.n(type)` for tags and `/` for alternatives with disjoint initial event classes.

The subset excludes recursive rules, computed keys, indefinite containers and overlapping choices. Wire integers are native CBOR major types zero and one. The validator treats tags as explicit schema nodes.

Run the [portable example](../crates/thin-rust-cddl/examples/thin-rust-cddl-portable.rs).
See [OPTIMIZATIONS](../crates/thin-rust-cddl/OPTIMIZATIONS.md) for storage bounds.

### `thin-rust-cddl-rust`

Generate a typed Rust record from CDDL. Pass a compiled schema, root rule, ASCII model name and `core::fmt::Write` destination to `generate`. Compile the emitted model with `thin-rust-cbor-typed` and `thin-rust-cbor-derive`. The application needs no schema parser.

Optional, nested, tagged and choice fields and exact string sizes require schema validation. Generation refuses them with `Error::Unsupported`. The generator checks the model name before emission.

Run the [portable example](../crates/thin-rust-cddl-rust/examples/thin-rust-cddl-rust-portable.rs).
See [OPTIMIZATIONS](../crates/thin-rust-cddl-rust/OPTIMIZATIONS.md) for storage bounds.

### `thin-rust-time`

**What it is.** RFC 3339 dates, times and offsets, with the calendar arithmetic
of the years 0000 to 9999.

**Why use it.** The caller states whether a space may separate the date and
time and where a leap second may stand. Reading and writing need only `core`,
and each refusal of a text names the byte offset of the fault. Equal instants have one
spelling, so a written text can enter a digest.

**Where it came from.** Written for thin-rust from RFC 3339.

**Alternative uses.** The first is the crate's portable example. The others
were not compiled or run for this guide.

- Bring log times with different offsets to one UTC spelling: read each with
  `parse_date_time`, take `DateTime::instant` and write it with
  `Instant::format_to_slice`. You supply the text, both policies and the buffer.
- Count the days between two dates that you supply: subtract the results of
  `Date::days_since_epoch`.
- Find the weekday of a `Date` that you supply: day 0 is a Thursday, so take
  `rem_euclid(7)` of `Date::days_since_epoch`, which also holds before 1970.

**Pairs with.** `thin-rust-error`, whose visitor reads the code and the fields
of a refusal.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-time/OPTIMIZATIONS.md)

### `thin-rust-gcd`

**What it is.** The greatest common divisor of two `u128` values, as one
`const` function.

**Why use it.** It brings no dependency and is fast on small values, such as
the strides of a record layout.

**Where it came from.** Written for thin-rust from Euclid's algorithm.

**Alternative uses.** The first is the crate's portable example. The others
were not compiled or run for this guide.

- Decide whether two regular strides can put two elements a given distance
  apart: `gcd` of the strides must divide the distance. The example does this
  for strides 96 and 160.

**Pairs with.** Nothing is needed beside it.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-gcd/OPTIMIZATIONS.md)

### `thin-rust-glob`

**What it is.** Compiled Unicode glob patterns and ordered pattern sets. A
pattern compiles once, matches without allocating and refuses a decision that
exceeds a stated work allowance. A set reports every matching index.

**Why use it.** It brings no dependency beyond the thin-rust allocation and
error crates, and it builds for WebAssembly without `std`. Its syntax is
stated completely in [SPEC.md](../crates/thin-rust-glob/SPEC.md).

**Where it came from.** Moved from the glob crate of PurRDF at a reviewed
revision, with each file's origin checked. The IRI selection and the RDF plans
stay in PurRDF.

**Alternative uses.** The portable example routes three paths with one set and
refuses a match that exceeds its work allowance. It is compiled and run by the
crate's gate; the other uses were not run for this guide.

- Route a path to a handler by giving each handler a pattern in a
  `CompiledGlobSet`. The caller supplies the path, a work allowance and a slice
  with one place for each pattern to `CompiledGlobSet::match_literal`. It returns
  every matching index in source order, and the caller picks the one it wants.

**Pairs with.** `thin-rust-allocation`, when a caller wants a byte limit on the
compiled program.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-glob/OPTIMIZATIONS.md)

### `thin-rust-base64`

**What it is.** Strict base64 in two forms of RFC 4648: the standard alphabet
with padding of section 4, and the URL-safe alphabet of section 5 without
padding.

**Why use it.** Writing and reading use buffers that the caller owns and need
only `core`. A reader takes standard text in pieces, and every refusal names a byte
offset and writes nothing.

**Where it came from.** Written for thin-rust from RFC 4648.

**Alternative uses.** The first is the crate's portable example. The others
were not compiled or run for this guide.

- Read a wrapped message body: choose `Whitespace::Skip` and feed each line.
- Refuse a second spelling of a signature or a key: read with
  `Whitespace::Refuse`. Either choice refuses unused bits.
- Check an upload before storing it: `decoded_len` validates and sizes the
  text and writes nothing.
- Build a JSON Web Signature or a JSON Web Key thumbprint: write each part with
  `encode_url_to_slice`.

**Pairs with.** `thin-rust-error`, whose visitor reads the code and the
fields of a refusal.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-base64/OPTIMIZATIONS.md)

### `thin-rust-quoted-printable`

**What it is.** Quoted-printable body encoding and decoding of RFC 2045,
section 6.7.

**Why use it.** Writing and reading use caller buffers and need only `core`.
Every refusal of a text names a byte offset, and no refusal writes anything.

**Where it came from.** Written for thin-rust from RFC 2045.

**Alternative uses.** The first is the crate's portable example. The others
were not compiled or run for this guide.

- Write a text body: size the buffer with `encoded_len`, then call
  `encode_to_slice` with `Content::Text`.
- Read a text body: `decoded_len` validates and sizes the text and writes
  nothing.

**Pairs with.** `thin-rust-mime-transfer`, for Base64 bodies and header words.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-quoted-printable/OPTIMIZATIONS.md)

### `thin-rust-mime-transfer`

**What it is.** Base64 message bodies of RFC 2045, section 6.8, and the encoded
words of RFC 2047.

**Why use it.** Writing and reading use caller buffers and need only `core`. The
caller keeps control of the header context, the limits and the charset
conversion, and offsets count from the start of the body or the word.

**Where it came from.** Written for thin-rust from RFC 2045 and RFC 2047.

**Alternative uses.** The first is the crate's portable example. The others
were not compiled or run for this guide.

- Write an attachment and a subject in another language, then read both back.
- Recover a body damaged in transport: `Foreign::Ignore` skips the characters
  that do not belong to Base64.
- Validate a stored body: `base64_body_decoded_len` checks and sizes it and
  writes nothing.

**Pairs with.** `thin-rust-quoted-printable`, for quoted-printable bodies.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-mime-transfer/OPTIMIZATIONS.md)

### `thin-rust-markdown`

**What it is.** A reader for the syntax of Markdown: CommonMark 0.31.2 with the
tables, task lists, strikethrough, autolinks and tag filter of GitHub Flavored Markdown.

**Why use it.** Every event has the byte range that it was read from, so a caller can
quote, check or change one part of a document and leave the other bytes alone. The caller
sets the limits, and unfinished or nested constructs cannot make the time grow out
of proportion to the text. It carries a table from Unicode data, so a copy keeps the
notice of the Unicode License as well.

**Where it came from.** Written for thin-rust from the CommonMark specification 0.31.2
and the GitHub Flavored Markdown specification 0.29.

**Alternative uses.** The first is the crate's portable example. The others were not
compiled or run for this guide.

- List the links of a document: for each `Event::Start(Tag::Link)` from `Document::events`, take the
  `destination` and slice the source with the byte range. The caller supplies the
  source, the `Limits` and the names of character references.
- Check the headings of a set of documents: take `Tag::Heading` and the texts inside it.
  Keep one `Scratch` and read each document with `parse_in`.
- Test the code in a guide: collect the `Event::Text` of each `Tag::CodeBlock` whose
  `info` names a language. The caller compiles it.
- Move a site: write a new link over the byte range of each `Event::Start(Tag::Link)`, and copy every
  other byte. The caller supplies the new destinations and writes the whole link with
  its text, because the range covers both.

**Pairs with.** `thin-rust-regex`, whose Unicode categories it uses, and
`thin-rust-error`, which reads the fields of a refusal.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-markdown/OPTIMIZATIONS.md)

### `thin-rust-org`

**What it is.** A reader for the syntax of Org documents. `parse` takes the source,
your task words and a `Limits` value. It returns a list of `Event` values. Each event
has a byte range and an `EventKind`. The ranges cover every byte of the source once, in
order. The crate needs `alloc` but no standard library. It forbids unsafe code and
supports `wasm32-unknown-unknown`. It reads syntax only. It writes no Org, evaluates
nothing and checks no calendar.

**Why use it.** You can point each result back to the exact bytes of your source. The
events hold ranges and copy no text. You set every limit: source length, event count,
heading depth, and the number and length of task words. There are no defaults. The work
grows linearly with an accepted source. A refusal is an `OrgError` with an offset, and
`parse` returns no events with it. The reader does not guess at spellings that its profile leaves
open. For example, it refuses a `++1w` repeater, a `[x]` checkbox and a closed
`:NOTES:` drawer. It also refuses every named block except `comment` and `src`, so a
`#+begin_quote` line stops the read. Check the
[refused forms](../crates/thin-rust-org/README.md#refused-forms) against your documents
before you adopt it.

**Where it came from.** Written for thin-rust from its own profile of the Org syntax.
The [accepted forms](../crates/thin-rust-org/README.md#accepted-forms) are listed with
what stands behind each spelling.

**Alternative uses.** The crate's rustdoc example compiles the first use below. Its
portable example compiles the second and third. The others were not compiled.

- Outline a document. Use `parse` and `EventKind::Heading` with `level`, `title` and
  `parent`. `parent` is a position in the event list.
- Collect link targets. Use `EventKind::Link` and slice the source with `path`. Links
  that start with `attachment:` arrive as `EventKind::AttachmentLink` instead.
- Gate files on the profile. Call `parse` under your `Limits` and report
  `OrgError::UndecidedSpelling` by its `offset`. Other variants cover other refusals.
- Index the notes of a folder. Make one `Reader` and call `visit` for each note. Keep what
  the visitor collected only when the call returns `Ok`.
- List open checkboxes. Match `EventKind::Checkbox(Checkbox::Unchecked)` and take the
  position from `Event::range`.
- Gather dates for an agenda. Match `EventKind::Planning` with its `PlanningKeyword`,
  then `EventKind::Timestamp` with `active`, `time` and `repeater`. The date is the ten
  bytes after the opening bracket. Only the first keyword of a planning line has a
  `Planning` event.

**Pairs with.** `thin-rust-error`, because `OrgError` implements its `StructuredError`
trait. You can read a stable code that starts with `org.` and typed fields without
parsing a message. `thin-rust-regex`, because the reader already depends on it for the
Unicode categories of tag characters. You can also use it to search a title or another
range that an event gives you. A search with its `try_find` takes `MatchLimits`, so
you can bound that step too.

**Performance page.** See
[OPTIMIZATIONS.md](../crates/thin-rust-org/OPTIMIZATIONS.md) for memory use, the work
bound and the trade-offs.

### `thin-rust-mime`

**What it is.** A reader for the structure of a MIME message, after RFC 2045,
RFC 2046 and RFC 5322.

**Why use it.** The events borrow from the message and account for every byte, so
they also write it back. The caller sets the limits, and nested or damaged parts
cannot make the reader allocate.

**Where it came from.** Written for thin-rust from RFC 2045, RFC 2046 and
RFC 5322.

**Alternative uses.** The first is the crate's portable example. The others
were not compiled or run for this guide.

- Copy a message and find its tables by media type.
- Remove an attachment: leave out the delimiter before one part and the events
  of that part, and join the rest.
- Read an HTTP form body: parse its Content-Type, put that field and an empty line
  before the body, and read the result as a message.

**Pairs with.** `thin-rust-mime-transfer` and `thin-rust-quoted-printable`, which
decode the bodies.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-mime/OPTIMIZATIONS.md)

### `thin-rust-blake3`

**What it is.** BLAKE3: a hash, a keyed hash, a key derivation function and
output of any length, for one slice, a message in parts, a batch of short
messages or a tree over your own workers.

**Why use it.** It depends on `thin-rust-error` alone, needs only `core`,
allocates nothing and starts no thread. Long messages use the vectors of the
processor, and the portable path gives the same bytes everywhere.

**Where it came from.** The BLAKE3 module of PurRDF's `purrdf-hash`, which
names the content and the records of that workspace.

**Alternative uses.** The first three were compiled and run as the crate's
portable example. The others were not compiled or run for this guide.

- Name a blob in a content store by its `hash`. Many small blobs go through
  one `hash_batch`.
- Sign cookies with `keyed_hash` under a key from `derive_key`, one context
  for each purpose. Compare the tag in constant time.
- Hash a large file on several machines: each takes the
  `subtree_chaining_value` of its piece, and one joins the values.
- Fill a test file with repeatable bytes. Seek in an `OutputReader` and
  call `buffered()` for many reads within the same block.
- Derive several keys from fragmented material. Prepare one
  `DeriveKeyContext` and call `streaming()` for each key.
- Prove that one block belongs to a file: keep the chaining values beside its
  path to the root and join them again.

**Pairs with.** `thin-rust-hex`, which renders a digest as text and reads it
back.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-blake3/OPTIMIZATIONS.md)

### `thin-rust-block`

**What it is.** The buffer for the incomplete block of a hash function, the
padding of a Merkle–Damgård hash, and an array that is overwritten on drop.

**Why use it.** It has no dependency, needs only `core`, allocates nothing and
contains no unsafe code. It leaves the compression function to the caller.

**Where it came from.** The block buffer of PurRDF's `purrdf-hash`, which the
hash functions of that workspace share. It moved here through
`thin-rust-sha2` and serves the crates for MD5 and the SHA functions.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Build another padded block hash: call `absorb` for each part and `finish`
  with the length in the form of its specification.
- Cut a stream into fixed records: call `absorb` and handle each whole block.
  The caller supplies the stream and what it does with a rest.
- Hold a short key for one operation in a `SecretBytes`, which is overwritten
  when it is dropped.

**Pairs with.** `thin-rust-md5`, `thin-rust-sha1`, `thin-rust-sha2` and
`thin-rust-sha3`, which are built on it.

Use `try_finish_within` to pad a stream at its runtime block width
without exposing the buffered bytes.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-block/OPTIMIZATIONS.md)

### `thin-rust-md5`

**What it is.** MD5 for one slice or for a message in parts. A digest is an
array of 16 bytes. MD5 is broken for security: two messages with one digest
are made in seconds.

**Why use it.** A format or protocol names MD5. The crate needs only `core`,
depends on `thin-rust-block` alone, contains no unsafe code and allocates
nothing. Every target runs the same code.

**Where it came from.** The MD5 module of PurRDF's `purrdf-hash`, which
serves the SPARQL `MD5()` function of that workspace.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Hash many legacy records with one hasher. Call `finalize_reset` after each.
  Use `Md5::digest_parts` when a record arrives as borrowed slices.
- Check a file against a list from `md5sum` for accidental damage: call
  `update` with each part that you read. The caller supplies the parts and the
  list.
- Skip a repeated part among files that your own program writes: call
  `Md5::digest` on each part. The caller supplies the parts and keeps the
  digests already seen. A caller that must not trust the data uses
  `thin-rust-sha2`.
- Resume from a common prefix: `clone` a hasher that has absorbed it.

**Pairs with.** `thin-rust-hex`, which renders a digest as text and reads it
back.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-md5/OPTIMIZATIONS.md)

### `thin-rust-sha1`

**What it is.** SHA-1 for one slice or for a message in parts. A digest is an
array of 20 bytes. SHA-1 is not collision resistant.

**Why use it.** A format or protocol names SHA-1. The crate needs only `core`,
depends on `thin-rust-block` alone and allocates nothing. Processor
instructions serve it where they exist, and the portable path gives the same
digests everywhere.

**Where it came from.** The SHA-1 module of PurRDF's `purrdf-hash`, which
serves the SPARQL `SHA1()` function and the derivation identifiers of that
workspace. The form without the standard library was added here.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Hash a batch of independent records with `Sha1::digest_many_into` and
  keep their 20-byte digests in caller storage.
- Name a file as Git does: hash the header `blob`, a space, the length, a zero
  byte and then the content. The caller supplies the header.
- Compute an OpenPGP version 4 fingerprint over the framed key packet. The
  caller supplies the framing.
- Skip a repeated part among files that your own program writes. A caller that
  must not trust the data uses `thin-rust-sha2`.
- Teach what a processor instruction gains: time one message on each path of
  `Sha1Backend::all_available`.

**Pairs with.** `thin-rust-hex`, which renders a digest as text and reads it
back.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-sha1/OPTIMIZATIONS.md)

### `thin-rust-sha2`

**What it is.** SHA-224, SHA-256, SHA-384 and SHA-512 for one slice, for a
message in parts and, with SHA-256, for sixteen short messages together. A
digest is an array of bytes.

**Why use it.** It depends on `thin-rust-block` alone, needs only `core` and
allocates nothing. Processor instructions serve it where they exist, and the portable
path gives the same digests everywhere. Every path answers to the published
vectors of NIST.

**Where it came from.** The SHA-2 module of PurRDF's `purrdf-hash`, which
identifies the content of that workspace. The form without the standard
library and the choice between a parallel and a serial batch were added here.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Choose the width from a field in a file: keep a `&mut dyn Digest` and read
  the result from a buffer of `MAX_OUTPUT_LEN` bytes.
- Check a download while it arrives: call `update` with each part and compare
  the digest at the end. The caller supplies the parts.
- Fingerprint every row of a table: fill a `Sha256Batch` with the fields of
  each row as its parts, separated as the caller decides.
- Resume from a common prefix: `clone` a hasher that has absorbed it.
- Teach what a processor instruction gains: time one message on each path of
  `Sha256Backend::all_available`.

**Pairs with.** `thin-rust-hex`, which renders a digest as text and reads it
back.

Hash independent borrowed slices with `Sha256::digest_many`. Use
`finalize_reset_array` to start a new message on the same path.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-sha2/OPTIMIZATIONS.md)

### `thin-rust-sha3`

**What it is.** SHA3-224, SHA3-256, SHA3-384 and SHA3-512 for one slice or a
message in parts, and `SHAKE128` and `SHAKE256` with output of any length.

**Why use it.** It depends on `thin-rust-block` alone, has no unsafe code,
needs only `core` and allocates nothing. Every target runs the same code. The
state and the incomplete block are overwritten when a value is dropped.

**Where it came from.** The SHA-3 module of PurRDF's `purrdf-hash`, which
serves the hashes of a query language and the sampling of post-quantum
schemes.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Stretch a seed: absorb it into `Shake256` and read as many bytes as the
  caller needs from the `ShakeReader`.
- Draw samples with rejection: `squeeze` three bytes at a time until enough
  draws are accepted.
- Make a digest of a chosen length: call `Shake128::digest` with an output of
  that length.
- Process independent messages on one hasher with `Sha3::finalize_reset`.
  Use `Shake::finalize_into_reset` for a fixed amount of SHAKE output.
- Resume from a common prefix: `clone` a hasher or a sponge that has absorbed
  it.

**Pairs with.** `thin-rust-hex`, which renders a digest as text and reads it
back.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-sha3/OPTIMIZATIONS.md)

### `thin-rust-crc32`

**What it is.** CRC-32/ISO-HDLC, the checksum of gzip, zip and PNG, for one
slice or a message in parts.

**Why use it.** It has no dependency, needs only `core`, allocates nothing
and cannot fail. Processor instructions serve long inputs, and the portable
path gives the same value everywhere.

**Where it came from.** The checksum module of PurRDF's `purrdf-hash`, which
checks the gzip data of that workspace. The path on 512-bit vectors and the
form without the standard library were added here.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Guard a message on a serial line: append the value of `Crc32::checksum`
  and compare it on arrival. The caller supplies the framing.
- Write a PNG file: call `update` with the type and then the data of each
  chunk, and store the value with the high byte first.
- Find the first damaged record of a log: keep one `Crc32` over the file and
  call `finalize` after each record, which leaves the state in place.
- Skip an unchanged block when copying a disk image. A caller that must not
  trust the data compares the bytes or uses a cryptographic digest.
- Teach what a processor instruction gains: time one input on each path of
  `Crc32Backend::all_available`.

**Pairs with.** `thin-rust-hex`, whose `Lower` renders the four bytes of a
value as text.

Join ordered checksums with `Crc32::combine` when the bytes of each
part have already been read and released.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-crc32/OPTIMIZATIONS.md)

### `thin-rust-deflate`

**What it is.** DEFLATE and gzip in both directions, for a whole slice or a
stream in parts. For PNG, `zlib::compress` packs the filtered rows into one
stream and `zlib::decompress_with_limit` checks the joined IDAT payloads
under an output limit.

**Why use it.** Streaming uses bounded working memory and no outside
package. For repeated reads, `gzip::GzipIndex` validates a file once and
supports seeks across members. `gzip::ChunkEncoder` splits work across
threads with the same compressed bytes for every worker count. A limit stops data
that expands without end, a refusal names its offset, and the encoder gives
the same bytes on every machine. `GzipDecoder::try_feed_member_with`
lends the decoded data to a parser and can resume after a sink refusal.

**Where it came from.** PurRDF's `purrdf-deflate`, which reads and writes
the compressed graph files of that workspace. The offset of every refusal, the
form without the standard library and the safe forms of its copy and hash loops
were added here.

**Alternative uses.** The crate's portable example exercises the first three.
The others were not compiled or run for this guide.

- Read a compressed upload in a browser as it arrives. Give each part to
  `GzipDecoder::feed` and stop at the limit.
- Read one gzip member from a file that goes on with other data:
  `GzipDecoder::feed_member` stops at the end of the member and says how much
  input it took.
- Append records to one gzip file with `gzip::append_member`. Keep one
  `Deflater` and call `gzip::try_reserve` before each record.
- Compare two texts by how well one helps to compress the other: take the
  lengths of `deflate::compress` for each and for both together.
- Keep one compressed file for one content: the bytes hold no time and no
  host, so equal input gives equal files.
- Send a live log over a compressed channel: call `GzipWriter::flush` after
  each record. The caller supplies the channel.
- Front-code a sorted word list: `common_prefix_len` gives the part that a
  word shares with the one before it.

**Pairs with.** `thin-rust-crc32`, which checks each gzip member, and
`thin-rust-error`, whose visitor reads the code and the fields of a refusal.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-deflate/OPTIMIZATIONS.md)

### `thin-rust-zstd`

**What it is.** A Zstandard reader, writer and dictionary trainer. An encoder
can split the input into independently decodable frames.

**Why use it.** Set a window limit and a total output budget before decoding.
Check the length and dictionary identifier of each frame before reading its
content. Reuse storage across pages of a column or records of a log.

**Where it came from.** An independent implementation of
[RFC 8878](https://www.rfc-editor.org/rfc/rfc8878).

**Try it.** Train a dictionary on representative records. Measure the size
of records kept out of training, with and without the dictionary. Include
the cost of delivering the dictionary in the comparison.

**Pairs with.** `thin-rust-xxh64` supplies the frame checksum and
`thin-rust-error` inspects failures.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-zstd/OPTIMIZATIONS.md)

### `thin-rust-xxh64`

**What it is.** The hash function `XXH64` for one slice and for bytes in
parts, under any seed. The result is one 64-bit word.

**Why use it.** Zstandard frames and Parquet Bloom filters fix this function,
so a reader of either format needs exactly it. The crate has no dependency,
needs only `core`, allocates nothing and answers as the reference library
does. It reads long inputs at more than ten bytes a nanosecond on the measured
machine.

**Where it came from.** PurRDF's `purrdf-hash`, where the Zstandard codec and
the Parquet reader of that workspace share it.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Find damage in a file or a message that no one had reason to forge: store
  `hash` behind the bytes and compare on reading.
- Ask for the hash of every prefix of a log while it grows: `finish` leaves an
  `Xxh64` as it was.
- Build a Bloom filter or a sketch: call `hash` with one seed for each function
  it needs.
- Skip work on unchanged input: keep the hash of the last input of a build
  step. The caller accepts the small chance of an equal hash.

**Pairs with.** `thin-rust-sha2`, for bytes that someone may have changed on
purpose.

Use `hash_parts` for borrowed fragments in order without joining them.
Call `finish_with` on an absorbed prefix to inspect independent suffixes
without changing the stream.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-xxh64/OPTIMIZATIONS.md)

### `thin-rust-fnv`

**What it is.** The hash FNV-1a with 64 bits: one function for a slice of
bytes, and one that goes on from any state. Both run at compile time.

**Why use it.** A name in the source becomes a constant, and the same name read
at run time gives the same number on every target. The state is a plain `u64`,
so there is no type to carry. The crate has no dependency and needs only
`core`.

**Where it came from.** PurRDF's `purrdf-hash`, which names test runs, schema
fragments and loss records with it.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Dispatch on a word with a `match` over hashes from constants. Compare the
  word itself in the arm.
- Derive a seed for each test from its name: pass `fnv1a64` of the name to a
  generator, so that adding a test changes no other one.
- Compare the output of two builds: `fold` each line with a separator, and
  print one number.
- Number the events of a device without a table of texts: send `fnv1a64` of the
  text, and look it up in the source of the build.

**Pairs with.** `thin-rust-mix`, whose `splitmix64_finalize` spreads the result
for a table that uses its high bits.

Use `fold_parts` for a name split across slices. Use `fold_many` to
compute one hash per suffix from an existing prefix state.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-fnv/OPTIMIZATIONS.md)

### `thin-rust-mix`

**What it is.** Functions from one 64-bit word to the next: the `SplitMix64`
generator and its parts, numbers from −1 to below 1, and the linear
congruential generator of MMIX.

**Why use it.** Test data made from a seed is the same on every target, bit for
bit, so a failure can be made again from one number. The state is a plain
`u64`. Scalar draws work at compile time. The crate needs only `core`.

**Where it came from.** PurRDF's `purrdf-hash`, where the tests, benchmarks and
several indexes of that workspace draw from it.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Give each worker its own part of one stream: add a multiple of
  `GOLDEN_GAMMA` to the seed.
- Place an item on a level or a shard by its index: `splitmix64_step` of the
  index needs no state.
- Spread keys that count up before a table takes their low bits: use
  `splitmix64_finalize`.
- Scatter the stars of a game map: draw positions with `signed_unit_next`, and
  store the seed in place of the map.
- Make old test data again that was made with Knuth's constants: `lcg64_next`
  takes the increment.

**Pairs with.** `thin-rust-fnv`, which turns the name of a test into a seed.

Fill a disjoint range directly with `fill_splitmix64` or
`fill_signed_unit`. Check any one counter draw with `splitmix64_at`.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-mix/OPTIMIZATIONS.md)

### `thin-rust-fixed-hash`

**What it is.** A fast hasher with fixed keys that the standard maps and sets
take as their state. It gives no protection against someone who chooses the keys
of a map.

**Why use it.** One key gives one hash in every run of a program, so a failure that
depends on the order of a map can be made again, and a WebAssembly module needs no
source of random seeds. The hash is the same on every target where the `Hash`
implementation of the key makes the same calls there. The AES instructions of x86-64 and 64-bit
Arm compute it, and tables give the same value elsewhere. The crate can do without
the standard library and allocates nothing.

**Where it came from.** PurRDF's `purrdf-hash`, where the interning tables, joins
and caches of that workspace use it. The AES round and the kernel are written here,
from the specification of the value and FIPS 197.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Bound the work on one long key: `FixedHasher::try_write` asks the caller before
  each block of at most 64 bytes. The caller supplies the budget.
- Split items among workers by a hash that every worker computes for itself:
  encode the item as bytes in one fixed order, take `FixedHasher::hash_terminal` of
  them, and the remainder by the number of workers. The caller runs one release of
  the program on all of them, on any mix of processors. `hash_one` of the item
  serves only where its `Hash` implementation passes the same values on every
  target: a slice of `u16` passes its bytes in the order of the target.
- Intern texts in a table of indexes: `FixedHasher::hash_terminal` takes the text
  and a tag for its kind. The caller supplies the table and compares the texts.
- Hash a code of two short fields as one integer: `pack_short_bytes` packs each,
  and the caller adds the lengths.
- Find a bug that only one order of a map shows: give `FixedState` to the map in a
  test, and the order repeats in each run of that test program.

**Pairs with.** `thin-rust-xxh64` and `thin-rust-fnv`, whose functions are fixed by
a specification and fit a stored value.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-fixed-hash/OPTIMIZATIONS.md)

### `thin-rust-frame`

**What it is.** Length framing: each field behind its length in eight bytes,
into a buffer, a digest or any other sink. A second form frames a label and a
value with big-endian lengths, and `Domain` holds the name of a family of
preimages.

**Why use it.** Fields that are only joined lose their boundaries, so `ab`, `c`
and `a`, `bc` get one hash. A separator fails as soon as a field contains it.
Behind a length, no content of a field can move a boundary. The crate has no
dependency and depends on no digest, and its sink forms allocate nothing.

**Where it came from.** PurRDF's `purrdf-hash`, where the proofs, cache keys and
manifests of that workspace frame their fields with it.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Pack fields into a message of a fixed size. Use `frame_le_into` to leave
  the remaining slice untouched on refusal. Use `frame_le_display_into` to
  format a value once and fill in its length on success.
- Submit a label and payload together with `frame_be_labelled_parts`. When
  the destination takes one piece at a time, `try_frame_be_labelled_with`
  stops at the first error.
- Sign a request of a web service: frame the method, the path and the body into
  the signed bytes, behind a `Domain`. The caller supplies the signature.
- Key a cache on several texts: `frame_le_with` hands each framed text to the
  `update` of a `thin-rust-xxh64` state. The caller supplies the texts and
  accepts the small chance of an equal hash.
- Hash the text of a number without a string: `frame_le_display_with` takes the
  digits as they are rendered.

**Pairs with.** `thin-rust-sha2` and `thin-rust-sha3`, whose `update` takes each
part.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-frame/OPTIMIZATIONS.md)

### `thin-rust-multiset`

**What it is.** Two values of a multiset of 256-bit digests. `Multiset256` is a
sum and a count that members join and leave in any order.
`sorted_preimage_with` gives the bytes to hash for an identity.

**Why use it.** The sum is 48 bytes for a set of any size, and one change costs
a few nanoseconds. Two such values from two parts of a store add up to the
value of the whole. The documentation states which of the two values
holds against an attack, and why. The crate allocates nothing and leaves the
digest function to the caller.

**Where it came from.** PurRDF's `purrdf-hash`, where the segment store and the
text index of that workspace check their rows with it.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Find out that a copy of a store lost a row: keep one `Multiset256` on each
  side and compare them. `subtract` leaves the digest of a single lost row.
- Check a backup that is written by several workers: each keeps a sum of its
  part, and `combine` joins them in any order.
- Check that a shuffle or a sort lost nothing: `insert` the digest of each
  member into one `Multiset256` before and into another after, and compare the
  two. The caller supplies the digests.
- Give a build with many inputs one cache key: sort the digests of the inputs
  and hash the preimage of `sorted_preimage_with`.

**Pairs with.** `thin-rust-frame`, which holds the `Domain` type, and
`thin-rust-sha2` for the digests of the rows.

Apply a group of changes with `insert_slice` or `remove_slice`. Send
sorted members to a fallible writer with `try_sorted_preimage_with`.
Use `try_sorted_slice_with` to refuse a descending pair before writing.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-multiset/OPTIMIZATIONS.md)

### `thin-rust-ed25519`

**What it is.** Ed25519 signatures by RFC 8032 and the function X25519 by RFC
7748. One rule decides whether a signature holds, and each refusal names its
reason.

**Why use it.** Verifiers that read RFC 8032 apart can disagree on a signature.
This crate states its choices: a canonical scalar, canonical points, no point
of small order, and the equation without the factor 8. It needs only `core`
and four crates of this family, contains no unsafe code and allocates nothing.

**Where it came from.** Written for this project from RFC 8032 and RFC 7748.

**Alternative uses.** The first two were compiled and run as the crate's
portable example. The others were not compiled or run for this guide.

- Refuse a key that would accept one signature for many messages: call
  `VerifyingKey::verify_encoded_strict` with the bytes as they arrive. The
  caller supplies the message.
- Agree on a secret in a browser: call `x25519` with 32 bytes from the host's
  random source. The caller refuses a result of zeros and hashes the rest.
- Sign a header and a payload in separate buffers with `sign_parts`. Include
  lengths in the header when the field boundaries matter. Use
  `verify_strict_parts` to check the same bytes in any partition.
- Check many records under one public key with `VerifyingKey::prepare`.
  Keep the smaller `VerifyingKey` when storage matters more than setup.
- Sign the root of a log or a manifest: call `SigningKey::sign` on a digest
  framed by `thin-rust-frame` under a domain name. The caller supplies the
  domain and keeps the key.
- Use a public key in a map or a set: `VerifyingKey` has `Eq` and `Hash` on its
  bytes. The caller supplies the collection.
- Make a repeatable identity for a test: `SigningKey::from_bytes` takes any 32
  bytes, such as a digest of the name of the test.

**Pairs with.** `thin-rust-frame`, which gives several fields one unambiguous
preimage to sign, `thin-rust-sha2`, which makes a key from a shared secret, and
`thin-rust-hex`, which renders keys and signatures.

**Performance page.**
[OPTIMIZATIONS](../crates/thin-rust-ed25519/OPTIMIZATIONS.md)

### `thin-rust-aes`

**What it is.** AES-256 in GCM and GCM-SIV with either a detached tag or a tag
in the last 16 bytes of the buffer. A failed opening clears the buffer.
For protocols that require unpadded CBC, `Aes256Cbc` transforms whole blocks in
place. The protocol supplies authentication and a fresh unpredictable IV.

**Why use it.** Every target has a portable form without tables, so its time shows
nothing of the key or the text. x86-64 and 64-bit Arm take the instructions of the
processor. The default feature `std` finds them at run time. Without it the crate
takes the ones that the build target states, and the portable form where it states
none. It needs only `core` and two crates of this family, allocates nothing and
clears its keys. It makes no nonce and no key, so the host keeps the choice of both.

**Where it came from.** Written for this project from FIPS 197, NIST SP 800-38A,
NIST SP 800-38D and RFC 8452.

**Alternative uses.** The first two were compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Bind a ciphertext to its place: give the name of a record or its number to
  `encrypt_in_place_detached` as associated data. The caller stores the tag and the
  nonce beside the text.
- Compare a backend with another in the caller's own program:
  `Aes256Gcm::with_backend` takes `Backend::Portable` everywhere.
- Encrypt records in a browser: the caller supplies the nonce from the host's random
  source, or from a counter that never gives a value twice under one key. A counter
  that starts again after a reload repeats nonces, and a repeated nonce under GCM
  shows the difference of two texts and lets tags be forged.
- Seal from several writers under one key that share no counter: `Aes256GcmSiv` shows
  only the equality of two messages if two of them draw the same nonce.
- Exchange unpadded blocks under CTAP 2.1 PIN/UV protocol two. Reserve 16 bytes
  for the IV and call `Aes256Cbc::encrypt_in_place` on the rest.
- Authenticate without encrypting: seal an empty buffer with the message as
  associated data. The nonce rules stay the same.
- Seal in a program without an allocator: every method works on the caller's buffer.

**Pairs with.** `thin-rust-ed25519`, whose `x25519` gives two parties a secret,
`thin-rust-sha2`, which makes a key from it, and `thin-rust-frame`, which gives
several fields of associated data one unambiguous encoding.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-aes/OPTIMIZATIONS.md)

### `thin-rust-hmac`

**What it is.** HMAC-SHA-256 by FIPS 198-1, at once and in parts, HKDF-SHA-256 by
RFC 5869 and PBKDF2-HMAC-SHA-256 by RFC 8018. The first authenticates a message under a
key. The second derives keys from a secret of full strength. The third derives a key
from a password.

**Why use it.** It runs on the SHA-256 instructions of the processor where they exist
and gives the same bytes in WebAssembly. It allocates nothing and contains no unsafe
code. Each call overwrites its working state and the stack that it used. This is best
effort, and the documentation names what can remain.
The caller chooses the iteration count, and a count of zero is a typed refusal.

**Where it came from.** Written for this project from FIPS 198-1, RFC 5869 and RFC 8018.

**Alternative uses.** The first two were compiled and run as tests of the crate. The
others were not compiled or run for this guide.

- Check the digest share of a SLIP-0039 backup: `hmac` under its last 28 bytes, of
  which the first 4 are kept.
- Decrypt the secret of such a backup: four rounds of `pbkdf2` with an output of
  16 bytes.
- Stand in for a hardware token in a test: `hmac` of the 32-byte challenge under a
  32-byte key.
- Derive separate keys from one random key: `hkdf_extract` once and `hkdf_expand` with
  a different `info` for each. A random key needs no iterations.
- Sign a cookie or a link on the server that later checks it, with an expiry time in
  the message.

**Pairs with.** `thin-rust-frame`, which gives several fields one unambiguous encoding,
`thin-rust-aes`, which encrypts under a derived key, and `thin-rust-hex`, which writes a
code as text.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-hmac/OPTIMIZATIONS.md)

### `thin-rust-ecdsa`

**What it is.** ECDSA with SHA-256 by FIPS 186-5 over P-256 and secp256k1, with the
deterministic nonces of RFC 6979. It signs, verifies, derives public keys and reads the
33-byte compressed form. It also verifies over P-384 with SHA-384 and over P-521 with
SHA-512, from the uncompressed key and the DER signature of a certificate.

**Why use it.** One crate serves both curves of the AT Protocol and states its rule for
the upper half of `s`. It allocates nothing, reads no randomness, contains no unsafe
code and runs in WebAssembly. Signing takes time independent of the key, within the
limits that its README states. Dropping a signing key overwrites its scalar in place.

**Where it came from.** Written for this project from FIPS 186-5, SP 800-186, SEC 1,
SEC 2, RFC 6979, RFC 3279, ITU-T X.690 and the addition formulas in
[IACR ePrint 2015/1060](https://eprint.iacr.org/2015/1060).

**Alternative uses.** The first was run as a test of the crate, on the signature
fixtures of the AT Protocol. The others were not compiled or run for this guide.

- Check the signature of an AT Protocol commit: `verify` over its DRISL bytes.
- Check a JSON Web Signature of the algorithm `ES256` or `ES256K`: `verify_any_s` over
  the two base64 parts with the point between them.
- Give a build output a signature that a repeated build reproduces byte for byte:
  `SigningKey::from_bytes` over the 32 secret bytes of the key and `SigningKey::sign`
  over the bytes of the output. The same key and the same bytes give the same signature.
- Sign a short-lived token in a browser extension compiled to WebAssembly:
  `SigningKey::from_bytes` over the 32 secret bytes that the extension holds and
  `SigningKey::sign` over the bytes of the token.
- Check a certificate on P-384 under its issuer: `p384::VerifyingKey::from_uncompressed`
  over the point of the issuer, `p384::Signature::from_der` over the signature and
  `verify` over the signed bytes. This one was run as a test of `thin-rust-x509`.

**Pairs with.** `thin-rust-sha2` for a digest taken in parts, and `thin-rust-hex`, which
writes keys and signatures as text.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-ecdsa/OPTIMIZATIONS.md)

### `thin-rust-x509`

**What it is.** A strict reader of X.509 version 3 certificates in DER by RFC 5280, one
at a time or as a chain of up to 8. It takes ECDSA certificates on P-256, P-384 and
P-521.

**Why use it.** A verifier needs the exact bytes that were signed and no doubt about how
they were read. Each result borrows from the input, and each refusal names its cause and
byte offset. Sizes and counts have fixed limits, so a hostile certificate cannot make it
recurse or allocate. It contains no unsafe code and runs in WebAssembly. It reads and
does not verify: the signature, the clock and the chain links stay with the caller.

**Where it came from.** Written for this project from RFC 5280, RFC 5480, RFC 5758,
RFC 3739, ETSI EN 319 412-5 and ITU-T X.690.

**Alternative uses.** They were not compiled or run for this guide.

- List the certificates in a store that expire soon: `Certificate::parse` and
  `validity`, whose times compare in order.
- Name the organization behind a seal: `subject` and the attribute
  `OrganizationIdentifier`.
- Refuse a certificate authority where a leaf is expected: `basic_constraints` and
  `is_ca`.
- Check that a certificate declares the role of its signer: `qc_statements` and `types`.

**Pairs with.** `thin-rust-ecdsa`, which verifies the signature of each of the three
curves over `tbs`, and `thin-rust-base64`, which decodes the body of a PEM file.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-x509/OPTIMIZATIONS.md)

### `thin-rust-regex`

**What it is.** Regular expressions over UTF-8 text with Unicode 16.0 properties:
search, groups, splitting and replacement, and the syntax tree of a pattern.

**Why use it.** The time of one search grows linearly with the text for every pattern.
A single `MatchLimits` budget can cover each search, walk and replacement in a
request. A separate limit bounds the bytes appended by a replacement. The compiler
limits program size and reports the byte at fault in a malformed pattern. The crate
works without the standard library and contains no unsafe code. It carries
tables from Unicode data, so a copy keeps the notice of the Unicode License as well.

**Where it came from.** PurRDF's `purrdf-regex`, where the pattern facets of XML
Schema and the functions of XPath use it. The quoting of text, the types of the
syntax tree, the simplification of a repetition and two error texts are written for
this crate.

**Alternative uses.** The first two were compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Run a pattern on a server. Set `RegexBuilder::size_limit` and give each request
  its own `MatchLimits`. Pass that budget to `try_is_match`, `try_captures_iter`
  or `try_replace_all_into` and report a refusal to the caller.
- Mark the place of a mistake in a field for patterns: `Error::offset` gives the byte.
  The caller draws the mark.
- Translate a pattern to another dialect: walk the tree of `Parser::parse`, where
  modes, escapes and set operations are already resolved. The caller writes the other
  syntax.
- Make texts that match a pattern for a test: walk the same tree and choose a branch, a
  count and a character of `Class::ranges` at each node. The caller supplies the
  choices, for example from `thin-rust-mix`.
- List the characters of a general category or a block with `unicode::CATEGORIES` and
  `unicode::lookup`.

**Pairs with.** `thin-rust-error`, which reads the fields of a refusal, and
`thin-rust-args`, whose values often hold a pattern.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-regex/OPTIMIZATIONS.md)

### `thin-rust-stack`

**What it is.** A measure of the stack that the running thread has left, and a typed
refusal for a recursion that would use its last part. It also runs a closure on a stack
of a stated size.

**Why use it.** A limit on nesting guesses at the stack: the same depth fits one thread and
overflows another. This crate measures it, and a check costs a few instructions. The
caller gets an error it can report in place of an aborted process or a trapped instance. A
count of levels bounds a recursion on a system where the crate cannot read the stack, and
in WebAssembly, whose engine keeps the calls on a stack that no program can measure.

**Where it came from.** PurRDF's `purrdf-stack`, which guards the recursions of that
workspace. The budget counted in levels is written for this crate.

**Alternative uses.** The first was compiled and run as the crate's portable example. The
others were not compiled or run for this guide.

- Visit a tree with a function that cannot return an error: `walk` around it and
  `walk_is_low` in each level. The caller drops what the visitor wrote when the scope
  refuses.
- Find how much stack a function needs: run it in `on_stack` with smaller and smaller
  sizes until its checks refuse. The caller adds a check to each level, because two
  checks may be at most `MARGIN_BYTES` of stack apart.
- Give one deep pass of a small worker thread its own large stack with
  `on_stack_scoped`, which lets the closure borrow from the worker.
- Run a deep recursion of another library that builds a value with `Rc` inside: size
  the stack from the nesting of the input and call `on_stack_local`, which keeps the
  value on the calling thread.
- Choose between a recursive and an iterative form of an algorithm at run time from
  `remaining`. The caller supplies both forms.
- Schedule coroutines on stacks of their own, so that every check measures the right
  stack. The host installs `Context::on_floor` with `replace_context` once, when a
  coroutine starts. When it switches away it keeps the context that `replace_context`
  returns, and it puts that context back when the coroutine resumes. The kept context
  holds the open walks, reserves and levels of the coroutine. A new context in its place
  loses them, and a walk that must refuse no longer does.

**Pairs with.** `thin-rust-error`, which reads the fields of a refusal, and
`thin-rust-args`, whose values may set the size for `on_stack`.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-stack/OPTIMIZATIONS.md)

### `thin-rust-par`

**What it is.** Parallel maps, chunk plans, a two-way `join` and an in-place
sort over borrowed data, on a pool of threads that the caller creates, sizes
and owns.

**Why use it.** A call returns its values in input order. They are the values
of a plain loop, whatever the number of threads, if each one depends only on
its input. A value that keeps a trace of the state from `map_init` or
`map_chunks_init` follows the scheduling. A panic in the work reaches the
caller. The crate has no global pool, and outside a pool the same calls run in
order, as they do in WebAssembly.

**Where it came from.** The `purrdf-par` crate of PurRDF, which runs that
workspace's parsers, evaluators and index builds. The scoped pool, which
needs no unsafe code, was added here, and the donor's default pool was left
out.

**Alternative uses.** The portable example compiles and runs every operation.
The uses below were not compiled or run for this guide.

- Hash the files of a directory: pass the list to `map` inside
  `Pool::install`. The caller reads the files and chooses the digest.
- Render the tiles of an image: give `map_chunks_init` the tile list and a
  scratch buffer for each thread.
- Search for any one answer: return `ControlFlow::Break` from
  `for_each_until`. The caller records the index if the choice matters.
- Fold a tree: call `join` for the two halves and run small halves in place.
- Reproduce a fault without threads: run the same calls outside the pool.

**Pairs with.** `thin-rust-stack`, which bounds the depth of a recursion on
the thread that runs it, and `thin-rust-alloc-probe`, whose whole-process
window counts what the workers allocate.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-par/OPTIMIZATIONS.md)

### `thin-rust-testkit`

**What it is.** The test support of a crate in one development dependency:
property tests with shrinking, a runner for test programs without libtest, a
benchmark timer, golden files, scratch directories, frozen answers, seeded
streams, an exact rational oracle and a sweep over Unicode scalars.

**Why use it.** The development dependencies of a small crate are often its
largest tree. This one names only thin-rust crates. Its suites also run on
`wasm32-unknown-unknown`, with a JavaScript file as the host and no package.

**Where it came from.** PurRDF's `purrdf-testkit`, where the suites of that
workspace use it.

**Alternative uses.** The first was compiled and run as the crate's portable
example. The others were not compiled or run for this guide.

- Replace an implementation and prove that no answer changed: write the old
  answers with `vectors::Recorder`, delete the old code and check the new one
  with `CompactVectors::replay`.
- Compare exact text or bytes with `assert_snapshot!` or
  `assert_snapshot_bytes!`. Use the embedded form on WebAssembly.
  Review runtime fixture changes with `cargo thin-snap`. Pass options from
  `thin_rust_testkit::snapshot::json` to `assert_json_snapshot!`.
- Exercise a parser on each generated case with `Runner::run_text` and
  `prop::text::utf8`. Choose lengths in bytes.
- Feed a form validator only well-formed codes: enable the feature `regex` and
  draw them from `prop::string::regex("[A-Z]{3}-[0-9]{4}")`.
- Inspect a large file with `VerifiedVectors::parse` and iterate borrowed
  records. Use `into_compact` for random access through a shared field
  table or `into_indexed` for a slice of records with separate vectors.
- Reorder a fixture in place with `rng::shuffle`. Use `rng::permute` for a
  separate copy in the same seeded order.
- Grade the numeric answers of an exercise: `exact::Rational::to_f64` gives the
  one correct rounding.
- Find the edit that breaks a game rule: describe the moves with
  `prop::state_machine`, and read the shortest sequence that fails.
- Show that a plug-in for a browser reads no clock: run it inside
  `harness::without_host_clock_or_entropy` in Node.js.
- Test a program against each file of a directory: make one `harness::Trial`
  for each file, and select them by name on the command line.

**Pairs with.** `thin-rust-alloc-probe`, whose whole-process window needs the
serial form of `harness_main!`.

**Performance page.** [OPTIMIZATIONS](../crates/thin-rust-testkit/OPTIMIZATIONS.md)
