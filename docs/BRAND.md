<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust brand

Write **thin-rust** in lowercase with one hyphen, including at the start
of a heading. Use `thin-rust-<name>` for a package and `thin_rust_<name>`
for its Rust import path. Preserve the spelling of **Blackcat Informatics®
Inc.** in legal notices.

## The borrowed slice

The [thin-rust logo](thin-rust-logo.svg) shows the Blackcat family cat
holding a slice of thin-crust pepperoni pizza. **Thin crust, hold the C.**
Drop the letter from `thin-crust` and the name reads `thin-rust`. The
cat borrows a slice, just as a Rust caller can borrow a slice of data.

Keep the `cat-head-core` and `mouth-bite` groups and the `soft-white-glow`
filter intact. The `service-thin-crust` group holds the pizza between
those two layers. Keep the crust under the bite and the tip clear of the
bottom edge. Check the mark at icon size on light and dark backgrounds.
See the [artwork credits and license](../PROVENANCE.md#brand-artwork).

## Wordmark

Use the text wordmark on a plain, high-contrast background. Keep it legible
at small sizes and give it clear space on every side. Set technical examples
in a separate monospace face. Describe what a crate does in the caption.
Reserve speed and size claims for results with a reproducible comparison.

## Sharing cards

| Placement | Dimensions | Editable source | Upload |
| --- | --- | --- | --- |
| GitHub social preview | 1280 × 640 | [Wide SVG](social-preview.svg) | [Wide PNG](social-preview.png) |
| Square feed post | 1080 × 1080 | [Square SVG](social-preview-square.svg) | [Square PNG](social-preview-square.png) |

Each card includes the complete `thin-rust-logo` group, styles and
filter. Keep the group identical to the standalone SVG and place the
card transform on its parent. Use DejaVu Sans and keep the title and
mark clear of the crop edges.

From the repository root, render both cards with librsvg. Check the
results at thumbnail size.

```sh
rsvg-convert -w 1280 -h 640 docs/social-preview.svg -o docs/social-preview.png
rsvg-convert -w 1080 -h 1080 docs/social-preview-square.svg -o docs/social-preview-square.png
```

Upload the wide PNG under **Settings → Social preview** on GitHub. The
[README](../README.md) links the logo to the card on the same branch.
