<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-testkit

Test support for a crate that wants no outside package in its development
dependencies: property tests, a test runner, benchmarks, golden files, scratch
directories, frozen answers, seeded streams and an exact rational oracle.

Use this crate only under `[dev-dependencies]`. It uses other thin-rust
crates for hashing, hexadecimal conversion, mixing, error capture, byte
search and JSON. It has no outside dependencies.

```toml
[dev-dependencies]
thin-rust-testkit = "0.1.4"
```

## Example

```rust
use thin_rust_testkit::exact::Rational;
use thin_rust_testkit::prop::prelude::*;

prop_test! {
    #![prop_config(Config::with_cases(64))]

    // In a test file this function carries `#[test]`.
    fn a_quotient_rounds_to_the_closest_float(a in 1_i32..1000, b in 1_i32..1000) {
        let exact = Rational::from_i128(a.into())
            .div(&Rational::from_i128(b.into()))
            .map(|quotient| quotient.to_f64());
        prop_assert_eq!(exact, Some(f64::from(a) / f64::from(b)));
    }
}

a_quotient_rounds_to_the_closest_float();
```

A failing property prints the simplest input that it found and a text of
hexadecimal digits. `prop::replay` makes the input again from that text, so a
counterexample becomes an ordinary test. Use `prop_assert!` and its siblings,
not `assert!`, in a property that also runs on WebAssembly. A panic ends the
module there, before the input is simplified. The report then has the seed and,
for an input of up to 1,024 choices, its digits. If the panic comes while a
returned failure is simplified, the report keeps that failure and its simplest
input so far.

## Snapshots

Use a literal for a short expectation. The check compares exact bytes,
including line endings and final whitespace.

```rust
use thin_rust_testkit::assert_inline_snapshot;
assert_inline_snapshot!(format!("{}\n", 42), @"42\n");
```

`assert_snapshot!("help.txt", text)` reads `tests/snapshots/help.txt`
under the calling package at run time. Use `assert_snapshot_bytes!` for
binary data and `assert_debug_snapshot!` for pretty Debug text.
Add `**/tests/snapshots/* -text` to Git attributes. Use one stable name
per check. Names have up to 240 ASCII letters, digits, dots, underscores,
hyphens or at signs. Leading or trailing dots and device names are invalid.

Use `assert_snapshot!(embedded include_str!("snapshots/help.txt"), text)`
or `assert_snapshot_bytes!` with `include_bytes!` in the test source to
compile an existing file into a test, including
on WebAssembly. Edit inline and embedded references manually. A small
inline failure shows an escaped replacement. The fallible
`snapshot::Settings::check` also takes a borrowed reference through
`Storage::Resident`. Use a suffix for parameterized cases. Pass an iterator
of results to `snapshot::group` to report every difference in one panic.
Use `snapshot::Comparison` as an IO or formatting destination and call
`finish` to detect early end of stream.

Use `thin_rust_testkit::snapshot::json` for JSON types and options.
`assert_json_snapshot!("items.json", bytes)` accepts encoded text, bytes,
events or a value implementing `json::Json`. The inline form is
`assert_json_snapshot!(inline @"[]", "[]")`. Formatting preserves object
order, duplicate keys and number spellings. Pass `Options::sorted()` as
the last argument to sort keys and reject duplicates, or
`Options::exact()` to check encoded bytes. A difference includes a JSON
pointer when both documents fit the limits and parse successfully.

### Review named files

Install the native command with
`cargo install thin-rust-testkit --bin cargo-thin-snap`. Run these
commands from the same workspace root. A test failure remains a failure
even when capture succeeds.

```sh
cargo thin-snap test -- cargo test --locked -p my-crate
cargo thin-snap pending
cargo thin-snap review
cargo thin-snap verify -- cargo test --locked -p my-crate
```

Only `test` enables capture in its child. Any explicit test command works,
including `cargo nextest run`. Ignore `.thin-snap/` in Git. It holds the
session, including raw candidate data. Use a trusted local checkout and
keep it free of concurrent edits during review. Review shows complete
escaped values and prompts for each decision. Supply `-- COMMAND` to
`review` to verify immediately after resolving every record. For scripts,
use `accept NAME` or `reject NAME`, specifying the relative fixture path
for ambiguous names. Approval checks the original digest and replaces
one file atomically. Reject stale records and rerun. Use `discard` to
drop all pending records after conflicting writes or an interrupted run.
Verification runs the supplied command without capture or golden file
regeneration. Select the affected cases explicitly.

From a package root, `import FILE NAME` stages the exact payload following
a source-bearing Insta header. Check the final newline against independent
renderer output before approval. Use `inventory --complete FILE` only
with a full package list of expected names, one per line. It reports
unused files without deleting them. Filtered runs make no such inference.

## Modules

Use `check_splits` to compare the result of a complete input with every
two-part split, including an empty first or second chunk. The portable
example checks the digest of a segmented message.
Use `check_splits_at` for selected boundaries on larger inputs and
`check_chunks` for a sequence of cuts, including repeated offsets.

| Module | What it does | On WebAssembly |
| --- | --- | --- |
| `golden`, `assert_golden!` | Compares output with a file under `tests/golden/`, byte for byte | Compiles. There are no files |
| `TempDir`, `NamedTempFile`, `temp_dir!`, `temp_file!` | Makes a scratch path below the target directory and removes it at drop | Absent |
| `harness`, `harness_main!` | Runs plain functions, or cases made at run time, with the console output and the options of libtest | Yes, in Node.js |
| `prop`, `prop_test!` | Checks a property over generated input and shrinks a failure | Yes. It shrinks a failure of `prop_assert!`, not a panic |
| `bench`, `bench_group!`, `bench_main!` | Times a routine, with a bootstrap interval and a comparison with a saved run | Times. It saves nothing |
| `rng` | Repeatable streams from a seed | Yes |
| `exact` | Correct rounding of a decimal or a quotient, from integers alone | Yes |
| `vectors` | Records answers once and replays them against another implementation | Yes |
| `scalars` | Checks where a scanner stops, at each boundary of a set of Unicode scalars | Yes |
| `error_capture` | Reads the fields of a `StructuredError` without rendering it | Yes |
| `text` | Nested input, filler text, a hexadecimal dump, the output of a child process | Yes |
| `paths`, `workspace_root!` | Finds the workspace root and the Rust sources below a directory | Compiles. There are no files |

Use `prop::text::utf8(0..4096)` or `ascii` to bound a string by bytes.
`prop::text::fragments` bounds the number of selected parts. Use
`Runner::run_text` or `run_bytes` to borrow generated input for one case.
`run_covered` checks a minimum count of hits among passing cases.

The feature `regex` adds `prop::string`: `regex("[a-z]{1,8}")` gives strings
that match the entire pattern, and `any::<String>()` gives text without control
characters. The feature is off by default. Without it, Cargo does not build
`thin-rust-regex`, at version 0.1.0 or later. `string_regex` returns an error for a word boundary, an
anchor that cannot hold where it stands and a class without characters.

A test fails by a panic. The documentation of each item says when it panics
and which errors it returns.

## Reading and writing without temporary copies

For one pass over a vector file, `vectors::VerifiedVectors::parse` checks
the headers, count and digest before yielding any row. Each row borrows
the file and splits its encoded fields on demand. For repeated lookups,
call `into_compact` to share one field table across all rows. Use
`into_indexed` or `vectors::VectorFile::parse` when you need a slice of
`Record` values with a field vector per record. Both indexes support replay.

```rust
use thin_rust_testkit::vectors::{Recorder, VerifiedVectors};

let mut records = Recorder::new();
records.record(&["abc", "ABC"])?;
let mut text = String::new();
records.render_into(&mut text);
let file = VerifiedVectors::parse(&text)?;
for record in file.records() {
    assert!(record.fields().eq(["abc", "ABC"]));
}
let compact = file.into_compact();
let row = compact.get(0).expect("first body record");
assert_eq!(row.line, 3);
assert_eq!(row.fields, ["abc", "ABC"]);
# Ok::<(), thin_rust_testkit::vectors::VectorError>(())
```

`prop::Choices::write_hex` appends replay digits to an existing string.
`text::write_hex_dump` writes rows to any `fmt::Write` destination.
Use `rng::shuffle` to reorder a slice in place or `rng::permute` to
keep the original order alongside the new one.

Use `fields_array` for a fixed record width, `fields_into` for a reusable
slice and `replay_into` for a reusable answer. Fill existing byte slices
with `fill_bytes`. On native hosts use `TempDir::child_dir` and
`child_file` to isolate cases under a shared scratch root. Read process
output with `text::stdout_str` and `stderr_str`, or transfer ownership
with `into_stdout_utf8` and `into_stderr_utf8`.

## Variables

Only a test process reads these. No shipped thin-rust crate reads a variable
of this table.

| Variable | Values | Effect |
| --- | --- | --- |
| `THIN_RUST_REGENERATE_GOLDEN` | `1` | Writes each golden file that a test reaches from what the test produced. Any other value compares |
| `THIN_RUST_PROP_SEED` | A decimal `u64`, or hexadecimal digits after `0x` | The seed of every property, in place of the one made from its name. Another value is refused |
| `THIN_RUST_PROP_CASES` | A decimal `u32` from 1 | The number of cases, for a property whose configuration reads it with `Config::with_env_cases`. Another value is refused |
| `THIN_RUST_TEST_REQUIRE_EXACT` | `0`, `1` | With `1`, a test program on `harness` runs only with `--exact` and a filter, and fails unless each filter runs one case. Another value is refused |
| `THIN_RUST_BENCH_HOME` | A directory | Where saved runs live. The default is `thin-rust-bench` in the target directory |
| `THIN_RUST_BENCH_PERF_CONTROL`, `THIN_RUST_BENCH_PERF_ACK` | The paths of two pipes | The control pipes of Linux `perf`. `bench::counter::collect_instructions` sets both for the program that it counts. One without the other is refused |

The harness also reads the variables of libtest `RUST_TEST_THREADS` and
`RUST_TEST_NOCAPTURE`.

## Seeds

A property takes its seed from its name, so every machine sees the same cases.
Nothing reads the entropy of the operating system. A fixed seed gives the same
cases, the same shrunk failures and the same streams on every target and in
every version. `tests/seeds.rs` pins them.

## A suite on WebAssembly

The standard library has no command line, console, environment or clock on
`wasm32-unknown-unknown`. A test target that ends in `harness_main!` takes
them from the program that runs it. State the target without the runner of
libtest, and list its cases:

```toml
[[test]]
name = "vectors"
harness = false
```

```rust,ignore
fn an_answer_is_kept() {
    assert_eq!(2 + 2, 4);
}

thin_rust_testkit::harness_main!(an_answer_is_kept);
```

The repository holds the program for Node.js in two files without a package:
[`tools/wasm-test-runner.mjs`](https://github.com/Blackcat-Informatics/thin-rust/blob/main/tools/wasm-test-runner.mjs)
and
[`tools/wasm-test-host.mjs`](https://github.com/Blackcat-Informatics/thin-rust/blob/main/tools/wasm-test-host.mjs).
The archive of the crate does not contain them. Keep both in one directory of
your repository and name the first as the runner of Cargo:

```sh
export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node $PWD/tools/wasm-test-runner.mjs"
cargo test --target wasm32-unknown-unknown --test vectors
```

A module whose imports come from elsewhere too needs a runner of its own.
`createHost({ args, memory })` of the second file gives `imports`, the import
object of this crate, and `run`, which calls the start function and returns the
exit status. Join `imports` to the import object of the module:

```js
const host = createHost({ args, memory: () => instance.exports.memory });
const instance = new WebAssembly.Instance(module, { ...own, ...host.imports });
process.exitCode = host.run(() => instance.exports.main(0, 0));
```

The import module is `thin_rust_testkit_host`. `src/host.rs` states its calling
convention, for a host in another language. A second import module,
`thin_rust_testkit_probe`, serves the program that tests the runner.

A panic ends a WebAssembly module, so a run ends at its first failing case.
The report names that case and the number of cases that did not run.

`harness::without_host_clock_or_entropy` runs a computation while the clocks
and random sources of the JavaScript host throw. A module that must not read
them proves it there.

## Unsafe code

A native build forbids it. The build for `wasm32-unknown-unknown` has it in the
module `host` alone, for the calls of the imported functions that take a
pointer. It is the one way to reach them.

## Cost

Built for tests: a failure is explained before it is made fast.
[OPTIMIZATIONS](OPTIMIZATIONS.md) says what takes the time of a suite.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0`. The three complete license texts
accompany the crate.
