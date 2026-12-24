# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Verify the same reviewed source inventory at contribution and release time."""

import hashlib
import json
import re
from pathlib import Path

CODE = "MIT OR Apache-2.0 OR MulanPSL-2.0"
DOCS = "CC-BY-4.0"
LICENSES = {
    "LICENSE-APACHE": "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
    "LICENSE-MIT": "958c0e61f0ccde102a636644133533b4c76c939765acdbb790791f68546000f3",
    "LICENSE-MULAN": "eb7a1d713eb919b146787629e22e4c975cb701f529a65d4d7e0fcd417558bf1c",
    "LICENSES/CC-BY-4.0.txt": "d557539df68e771cc1eedcc91d13f70fca930e508d11eedcafa4b15db49e3744",
}


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def spdx(name, data, expected):
    lines = data.decode("utf-8").splitlines()
    tag = "SPDX-License-Identifier: "
    headers = [
        line.strip().removeprefix("<!-- ").removesuffix(" -->").lstrip("#/! ")
        for line in lines[:6]
    ]
    require(
        [h for h in headers if h.startswith(tag)] == [tag + expected],
        f"{name}: expected one SPDX header offering {expected}",
    )


TEXTS = {
    path: digest for path, digest in LICENSES.items() if path.startswith("LICENSE-")
}


def inventory(path, pkg, *, checkout=False):
    require(path.is_file(), f"{path}: missing reviewed provenance inventory")
    try:
        record = json.loads(path.read_bytes())
    except (ValueError, UnicodeError) as error:
        raise SystemExit(f"{path}: invalid provenance JSON: {error}") from error
    require(isinstance(record, dict), f"{path}: expected an inventory object")
    require(
        record.get("crate") == pkg["name"]
        and record.get("version") == pkg["version"]
        and record.get("license") == CODE,
        f"{path}: wrong package, version or license",
    )
    for key in ("origin", "review"):
        require(
            isinstance(record.get(key), str) and record[key].strip(),
            f"{path}: missing {key}",
        )
    files = record.get("files")
    require(
        isinstance(files, dict) and "Cargo.toml.orig" in files and "README.md" in files,
        f"{path}: list the original manifest, README and all source files",
    )
    local = record.get("unshipped", {})
    require(
        isinstance(local, dict) and not files.keys() & local.keys(),
        f"{path}: unshipped files must be separate from packaged files",
    )
    sources = files | local
    for name, digest in sources.items():
        require(
            isinstance(digest, str) and re.fullmatch(r"[a-f0-9]{64}", digest),
            f"{path}: expected a reviewed SHA-256 checksum for {name}",
        )
    generated = record.get("generated")
    require(isinstance(generated, dict), f"{path}: missing generated input records")
    for item, inputs in generated.items():
        require(
            item in sources and isinstance(inputs, str) and inputs.strip(),
            f"{item}: generated file needs a reviewed input record",
        )
    dependencies = record.get("dependencies")
    require(isinstance(dependencies, dict), f"{path}: missing dependency checksums")
    for name, digest in dependencies.items():
        require(
            isinstance(digest, str) and re.fullmatch(r"[a-f0-9]{64}", digest),
            f"{name}: expected a reviewed SHA-256 checksum",
        )
    return (sources if checkout else files), dependencies


def verify_sources(pkg, paths, *, records=Path("provenance")):
    """Match the complete crate checkout to reviewed bytes, including tests."""
    name = pkg["name"]
    root = Path(pkg["manifest_path"]).parent
    record = records / f"{name}.json"
    reviewed, _ = inventory(record, pkg, checkout=True)
    actual = {}
    for path in paths:
        relative = path.relative_to(root).as_posix()
        if relative in TEXTS:
            continue
        require(
            not path.is_symlink() and path.is_file(),
            f"{path}: expected a regular source file",
        )
        key = "Cargo.toml.orig" if relative == "Cargo.toml" else relative
        require(relative != "Cargo.toml.orig", f"{path}: reserved by Cargo")
        actual[key] = hashlib.sha256(path.read_bytes()).hexdigest()
    for license_name, digest in TEXTS.items():
        path = root / license_name
        require(
            path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest() == digest,
            f"{path}: missing or changed license text",
        )
    changed = sorted(
        key
        for key in actual.keys() | reviewed.keys()
        if actual.get(key) != reviewed.get(key)
    )
    require(not changed, f"{record}: missing, stale or unreviewed source: {changed}")
