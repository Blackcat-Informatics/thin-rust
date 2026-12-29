<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Licensing

© 2026 Blackcat Informatics® Inc.

## Code

Choose any one of these licenses for thin-rust code, including tools,
tests, generators, benchmarks and executable examples.

- [MIT License](LICENSE-MIT)
- [Apache License 2.0](LICENSE-APACHE)
- [Mulan Permissive Software License, Version 2](LICENSE-MULAN)

Mark each source file with the copyright notice and the full choice.

```text
SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0
```

Inherit `license.workspace = true` from the [workspace](Cargo.toml).
Include all three complete license texts in each crate archive. Identify
executable examples in a document separately under the code terms.

## Generated tables from Unicode data

A library that needs the properties of Unicode characters carries tables that a
tracked tool generates from the data files of one Unicode release. Those files are
under the [Unicode License v3](LICENSES/Unicode-3.0.txt), and so are the tables that
derive from them, in addition to the code terms.

- `UNICODE_TABLES` in [the provenance check](tools/provenance.py) names each such
  crate and the files that hold its tables. No other crate has them.
- The crate declares `(MIT OR Apache-2.0 OR MulanPSL-2.0) AND Unicode-3.0` in place of
  the inherited expression. Each table file states the same in its header. Every other
  source of the crate offers the code terms alone.
- The archive holds the text of the Unicode License as `LICENSE-UNICODE` beside the
  three code licenses.
- The data files stand in `tools/unicode/`, outside every archive. The inventory of
  the crate records each with its digest, and `make tooling` fails unless the tool
  gives the tracked tables from them.

`thin-rust-regex` and `thin-rust-markdown` are such crates. A user of one keeps the
notice of the Unicode License with a copy of the tables.

## Documentation

The [Creative Commons Attribution 4.0 International license](LICENSES/CC-BY-4.0.txt)
covers documentation, including the guides and issue forms. Use
`SPDX-License-Identifier: CC-BY-4.0`. When sharing an adaptation, credit
the copyright holder, link to the source and license and identify your
changes. See the [documentation credits](PROVENANCE.md#repository-materials).

## Contributions

Supply only code that you can offer under all three licenses. The
[origin rule](GOALS.md#verified-origin) decides whether existing source
moves here or is written anew. Keep externally licensed
data and derived tables outside the base crates, except for
[tables from Unicode data](#generated-tables-from-unicode-data). Record the evidence
described in [Provenance](PROVENANCE.md) before release.
