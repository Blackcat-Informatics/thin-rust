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

## Documentation

The [Creative Commons Attribution 4.0 International license](LICENSES/CC-BY-4.0.txt)
covers documentation, including the guides and issue forms. Use
`SPDX-License-Identifier: CC-BY-4.0`. When sharing an adaptation, credit
the copyright holder, link to the source and license and identify your
changes. See the [documentation credits](PROVENANCE.md#repository-materials).

## Contributions

Supply only original code that you can offer under all three licenses.
The [clean-room rules](GOALS.md#clean-room-implementations) also apply to
work whose copyright holder could authorize a copy. Keep externally licensed
data and derived tables outside the base crates. Record the evidence
described in [Provenance](PROVENANCE.md) before release.
