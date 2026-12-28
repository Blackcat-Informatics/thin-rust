# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Build the public crate guide offline. Only --refresh reads crates.io."""

import argparse
import hashlib
import json
import os
import re
from pathlib import Path

from provenance import require

SNAPSHOT = Path("docs/registry.json")
INDEX = Path("docs/capabilities.md")
VERSION = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+")
INTRO = """<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Crate index

Choose a crate by the operation and storage it requires. Each name links
to its API guide. Follow **Costs** for target differences, memory bounds
and measurements. **Example** runs on native hosts and WebAssembly in
`make wasm`. The {measurements} explains how to
measure a caller on each target.

| Crate | Resources and limits in this checkout | Try it |
| --- | --- | --- |
"""
DETAILS = """
## Dependencies and distribution

Names omit the prefix `thin-rust-`. Dependencies include direct normal
and build dependencies. A star marks a default feature. Crates with a native
kernel also provide a portable path for WebAssembly. A dash means none.

The {registry} records the newest stable,
non-yanked release found at refresh time, excluding reservations.
The offline check validates the record and regenerates the table. Only
`--refresh` checks archive contents against the registry.
Archive sizes count compressed bytes for that release alone. Measure the
linked size in the final application. Check the workspace version before
using a new operation.

| Crate | Workspace | Dependencies | Features | Native kernel | Release | Archive bytes |
| --- | --- | --- | --- | --- | --- | ---: |
"""


def latest(name, versions, get):
    candidates = []
    for version, entry in versions.items():
        require(entry["name"] == name, f"{name}: registry name mismatch")
        if VERSION.fullmatch(version) and version != "0.0.0" and not entry["yanked"]:
            candidates.append(version)
    if not candidates:
        return None
    version = max(candidates, key=lambda v: tuple(map(int, v.split("."))))
    data = get(f"https://static.crates.io/crates/{name}/{name}-{version}.crate")
    digest = hashlib.sha256(data).hexdigest()
    require(data and digest == versions[version]["cksum"], f"{name}: archive mismatch")
    return {"version": version, "bytes": len(data), "sha256": digest}


def resources(guide):
    sections = re.split(r"^## ", guide.read_text(encoding="utf-8"), flags=re.M)
    rows = [s.partition("\n")[2].strip() for s in sections[1:]
            if s.partition("\n")[0].strip() == "Resources"]
    require(len(rows) == 1 and rows[0] and "|" not in rows[0] and "\n\n" not in rows[0],
            f"{guide}: write one Resources paragraph suitable for the index")
    return " ".join(rows[0].splitlines())


def link(label, path):
    """Resolve each local destination from the generated page."""
    require(path.is_file(), f"{INDEX}: missing link target {path}")
    relative = Path(os.path.relpath(path, INDEX.parent)).as_posix()
    return f"[{label}]" + f"({relative})"


def render(packages, kernels, snapshot):
    require(isinstance(snapshot, dict) and snapshot.keys() == packages.keys(),
            f"{SNAPSHOT}: refresh the package list with tools/capabilities.py --refresh")
    overview = [INTRO.format(measurements=link("measurement guide", INDEX.with_name("measurements.md")))]
    details = [DETAILS.format(registry=link("registry snapshot", SNAPSHOT))]
    for name, package in sorted(packages.items()):
        folder = Path(package["manifest_path"]).parent
        guide = resources(folder / "OPTIMIZATIONS.md")
        short = name.removeprefix("thin-rust-")
        api = link(f"`{short}`", folder / "README.md")
        costs = link("Costs", folder / "OPTIMIZATIONS.md")
        example = link("Example", folder / "examples" / f"{name}-portable.rs")
        overview.append(f"| {api} | {guide} | {costs} · {example} |\n")
        deps = sorted({"`" + d["name"].removeprefix("thin-rust-") + "`" for d in package["dependencies"]
                       if d["kind"] != "dev"})
        features = package["features"]
        defaults = features.get("default", [])
        flags = [f"`{f}`" + ("★" if f in defaults else "")
                 for f in sorted(features) if f != "default"]
        kernel = "yes" if name in kernels else "—"
        release = snapshot[name]
        published, size = "—", "—"
        if release is not None:
            require(isinstance(release, dict)
                    and VERSION.fullmatch(str(release.get("version")))
                    and release["version"] != "0.0.0"
                    and type(release.get("bytes")) is int and release["bytes"] > 0
                    and isinstance(release.get("sha256"), str)
                    and re.fullmatch("[0-9a-f]{64}", release["sha256"]),
                    f"{SNAPSHOT}: invalid archive record for {name}")
            v = release["version"]
            published = f"[{v}](https://crates.io/crates/{name}/{v})"
            size = f"{release['bytes']:,}"
        details.append(
            f"| `{short}` | {package['version']} | {', '.join(deps) or '—'} | "
            f"{', '.join(flags) or '—'} | {kernel} | {published} | {size} |\n"
        )
    return "".join(overview + details)


def check(packages, kernels):
    expected = render(packages, kernels, json.loads(SNAPSHOT.read_bytes()))
    require(INDEX.is_file() and INDEX.read_bytes() == expected.encode(),
            f"{INDEX}: regenerate with python3 -B tools/capabilities.py")


def main():
    from check import KERNELS, workspace

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--refresh", action="store_true", help="verify published archives")
    args = parser.parse_args()
    packages = workspace()
    if args.refresh:
        from release import fetch, published

        snapshot = {n: latest(n, published(n, fetch), fetch) for n in sorted(packages)}
    else:
        snapshot = json.loads(SNAPSHOT.read_bytes())
    index = render(packages, KERNELS, snapshot)
    if args.refresh:
        SNAPSHOT.write_bytes((json.dumps(snapshot, indent=2) + "\n").encode())
    INDEX.write_bytes(index.encode())


if __name__ == "__main__":
    main()
