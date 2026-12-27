<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Provenance

## Repository materials

The [EntailKit repository at the source revision](https://github.com/Blackcat-Informatics/entailkit/tree/2839f1a72f058d92fe35dac70a61b7a77ef9fc03)
supplies the project conventions and the materials below, unless a row names another
source. © 2026 Blackcat
Informatics® Inc.

| Material | Origin and use |
| --- | --- |
| License texts | `LICENSE-MIT`, `LICENSE-APACHE`, `LICENSE-MULAN` and `LICENSES/CC-BY-4.0.txt` are unchanged. Each text states its own terms. |
| Unicode license text | `LICENSES/Unicode-3.0.txt` is the [text that Unicode, Inc. publishes](https://www.unicode.org/license.txt), unchanged. It states its own terms. |
| Community and documentation files | The reporting policy, code of conduct, citation, contributor and licensing guides, issue and pull request templates, branding and release guidance adapt the [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) originals for a family of independent crates. The security contact and public key are unchanged. |
| Project configuration | The checks, tool versions, action revisions and release controls follow EntailKit's conventions. The [code terms](LICENSING.md#code) apply to the thin-rust tools and workflows. |
| Generated records | Cargo produces `Cargo.lock`. Census produces `helpers-ledger.ttl` and `census-debt.ttl` from this workspace. These records support repository checks. |

## Brand artwork

The [logo and sharing cards](docs/BRAND.md) use the shared Blackcat
silhouette, bite and glow from the
[EntailKit logo](https://github.com/Blackcat-Informatics/entailkit/blob/2839f1a72f058d92fe35dac70a61b7a77ef9fc03/docs/entailkit-logo.svg)
and the layout of its
[sharing card](https://github.com/Blackcat-Informatics/entailkit/blob/2839f1a72f058d92fe35dac70a61b7a77ef9fc03/docs/social-preview.svg).
The thin-crust pizza and square layout are original to thin-rust.
The SVGs and rendered PNGs retain the source terms, © 2026 Blackcat Informatics® Inc.,
[MIT OR Apache-2.0 OR MulanPSL-2.0](LICENSING.md#code).

## Library contributions

Follow the [origin rule](GOALS.md#verified-origin). For source moved from
another Blackcat Informatics repository, record the donor repository, the
exact revision, the paths and the result of each check in the
[move procedure](PLAN.md#move-code-with-a-verified-origin). For a part
written anew, follow the
[rewrite procedure](PLAN.md#rewrite-code-with-a-doubtful-origin) and record
the public contract, specification versions and authorship. In both cases
record the rights to offer the three licenses, the inputs and terms of any
generated output and the review of that evidence.

Keep a reviewed inventory with each crate from its first contribution as
described in the [release guide](docs/releases.md#prepare-the-package).
Include the review evidence for generated files and excluded test sources.
The contribution check covers the checkout. Release verification also
checks the packaged files and dependency archives against that inventory.
A digest identifies the bytes reviewed.
Only a rights and origin review can establish whether they may ship.
