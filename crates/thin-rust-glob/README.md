<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-glob

Compiled Unicode glob patterns and ordered pattern sets. Each pattern compiles
once and matches without allocating. Every decision charges a caller-set work
allowance, so a pathological pattern refuses instead of running long. A set
reports which of its patterns match, and a caller-driven file-system walk
expands a path-mode set over a directory source that the caller supplies.

The matcher touches no host resource and builds without `std`. It has no
dependency outside `thin-rust-*`, and its only `thin-rust` dependencies are
`thin-rust-allocation` and `thin-rust-error`. The portable path contains no
`unsafe` code and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-glob = "0.1.0"
```

## Example

```rust
use thin_rust_glob::{CompiledGlob, CompiledGlobSet, Mode};

let glob = CompiledGlob::compile("src/**/*.rs", Mode::Path)?;
let report = glob.match_literal("src/lib/main.rs", 1_000)?;
assert!(report.matched);

let set = CompiledGlobSet::compile(&["*.md", "src/**"], Mode::Path)?;
let mut workspace = [0; 2];
let matches = set.match_literal("src/lib.rs", 1_000, &mut workspace)?;
assert_eq!(matches.indices, [1]);
# Ok::<(), Box<dyn std::error::Error>>(())
```

`Mode::Text` lets a wildcard cross a slash; `Mode::Path` stops ordinary wildcards
at a slash and gives whole-component `**` its recursive meaning. The syntax,
refusals and work law are specified in [SPEC.md](SPEC.md).

## Limits

- A refused pattern returns a typed `CompileError` with its original byte offset.
- A decision that exceeds its work allowance returns `MatchError::WorkExceeded`
  and no partial answer.
- Matching compares text verbatim. It does not normalize, fold case or decode
  percent escapes.
- Compilation and set storage go through a `thin-rust-allocation` admission
  account; the default `Resident` account admits every allocation.
- The file-system walk reads only the names and kinds the caller's source
  reports. It follows no links and reads no file contents.
