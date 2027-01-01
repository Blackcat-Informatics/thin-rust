# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Assemble the public guide without exposing the checkout to GitHub Pages."""

import re
import shutil
from pathlib import Path
from urllib.parse import urlsplit

CHAPTERS = {
    "README.md": "thin-rust",
    "docs/capabilities.md": "Crate index",
    "docs/composition.md": "A bounded record pipeline",
    "GOALS.md": "Goals",
    "PLAN.md": "Implementation plan",
    "docs/contracts/error.md": "Borrowed error inspection",
    "docs/contracts/args.md": "Command-line parsing",
    "docs/contracts/time.md": "Date and time text",
    "docs/THIN-RUST-FOR-FUN-AND-PROFIT.md": "thin-rust for fun and profit",
    "docs/HOW_TO_OPTIMIZE.md": "How to optimize",
    "docs/GENERAL_OPTIMIZATIONS_AND_STRUCTURE.md": "General optimizations and crate structure",
    "docs/census.md": "One copy with Census",
    "docs/measurements.md": "Performance baselines",
    "docs/fuzzing.md": "Fuzz targets",
    "docs/compatibility.md": "Compatibility",
    "CONTRIBUTING.md": "Contributing",
    "CODE_OF_CONDUCT.md": "Code of conduct",
    "SECURITY.md": "Security",
    "LICENSING.md": "Licensing",
    "PROVENANCE.md": "Provenance",
    "docs/BRAND.md": "Brand",
    "docs/releases.md": "Releases",
    "CHANGELOG.md": "Changelog",
}
ARTWORK = (
    "docs/thin-rust-logo.svg",
    "docs/social-preview.svg",
    "docs/social-preview.png",
    "docs/social-preview-square.svg",
    "docs/social-preview-square.png",
)
SOURCE = "https://github.com/Blackcat-Informatics/thin-rust/blob/main/"
LINK = re.compile(r"(?<=\]\()([^\s)]+)(?=\))")


def resolve_link(chapter, url):
    parts = urlsplit(url)
    if parts.scheme or parts.netloc or not parts.path:
        return url
    target = (Path(chapter).parent / parts.path).resolve()
    if not target.is_relative_to(Path.cwd()) or not target.is_file():
        raise SystemExit(f"{chapter}: broken link to {url}")
    path = target.relative_to(Path.cwd()).as_posix()
    if path == "README.md":
        return url.replace("README.md", "index.html")
    if path in CHAPTERS or path in ARTWORK:
        return url
    return SOURCE + path + (f"#{parts.fragment}" if parts.fragment else "")


def main():
    output = Path("site/src")
    if output.exists():
        shutil.rmtree(output)
    (output / "docs").mkdir(parents=True)
    for asset in ARTWORK:
        shutil.copyfile(asset, output / asset)
    summary = ["# Summary", ""]
    for path, title in CHAPTERS.items():
        source = Path(path).read_text(encoding="utf-8")
        rendered = LINK.sub(
            lambda match, page=path: resolve_link(page, match[1]), source
        )
        target = output / path
        target.parent.mkdir(exist_ok=True)
        target.write_text(rendered, encoding="utf-8")
        label = f"- [{title}]"
        summary.append(f"{label}({path})")
    (output / "SUMMARY.md").write_text("\n".join(summary) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
