# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Verify the same reviewed source inventory at contribution and release time."""

import hashlib
import json
import re
from pathlib import Path

CODE = "MIT OR Apache-2.0 OR MulanPSL-2.0"
DOCS = "CC-BY-4.0"
TABLES = f"({CODE}) AND Unicode-3.0"
# The crates that carry tables generated from Unicode data, each with the files
# that hold them. Only these crates offer the terms of TABLES, and only these
# files carry them in their header.
UNICODE_TABLES = {
    "thin-rust-markdown": ("src/folds.rs",),
    "thin-rust-regex": (
        "src/blocks.rs",
        "src/unicode/tables.rs",
        "src/unicode/tables/aliases.rs",
        "src/unicode/tables/case_variants.rs",
        *(f"src/unicode/tables/spans_{number:02}.rs" for number in range(13)),
    ),
}
# The folder of the data files, which no crate archive holds.
DATA = "tools/unicode"
UNICODE_TEXT = "e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96"
LICENSES = {
    "LICENSE-APACHE": "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
    "LICENSE-MIT": "958c0e61f0ccde102a636644133533b4c76c939765acdbb790791f68546000f3",
    "LICENSE-MULAN": "eb7a1d713eb919b146787629e22e4c975cb701f529a65d4d7e0fcd417558bf1c",
    "LICENSES/CC-BY-4.0.txt": "d557539df68e771cc1eedcc91d13f70fca930e508d11eedcafa4b15db49e3744",
    "LICENSES/Unicode-3.0.txt": UNICODE_TEXT,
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


def package_license(name):
    """Give the license expression that a crate declares."""
    return TABLES if name in UNICODE_TABLES else CODE


def package_texts(name):
    """Give the license texts that a crate ships, each with its digest."""
    return TEXTS | ({"LICENSE-UNICODE": UNICODE_TEXT} if name in UNICODE_TABLES else {})


def source_license(name, path):
    """Give the license expression in the header of a source file of a crate."""
    return TABLES if path in UNICODE_TABLES.get(name, ()) else CODE


def digests(path, what, value):
    """Require an object that maps each name to a SHA-256 digest."""
    require(isinstance(value, dict), f"{path}: missing {what} checksums")
    for name, digest in value.items():
        require(
            isinstance(digest, str) and re.fullmatch(r"[a-f0-9]{64}", digest),
            f"{path}: expected a reviewed SHA-256 checksum for {name}",
        )
    return value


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
        and record.get("license") == package_license(pkg["name"]),
        f"{path}: wrong package, version or license",
    )
    for key in ("origin", "review"):
        require(
            isinstance(record.get(key), str) and record[key].strip(),
            f"{path}: missing {key}",
        )
    files = record.get("files")
    require(
        isinstance(files, dict) and {"Cargo.toml.orig", "README.md", "raf.ttl"} <= files.keys(),
        f"{path}: list the original manifest, README, raf.ttl and all source files",
    )
    local = record.get("unshipped", {})
    require(
        isinstance(local, dict) and not files.keys() & local.keys(),
        f"{path}: unshipped files must be separate from packaged files",
    )
    sources = files | local
    digests(path, "source", sources)
    generated = record.get("generated")
    require(isinstance(generated, dict), f"{path}: missing generated input records")
    for item, inputs in generated.items():
        require(
            item in sources and isinstance(inputs, str) and inputs.strip(),
            f"{item}: generated file needs a reviewed input record",
        )
    tables = UNICODE_TABLES.get(pkg["name"], ())
    require(
        bool(digests(path, "data", record.get("data", {}))) == bool(tables)
        and generated.keys() >= set(tables),
        f"{path}: a crate with Unicode tables, and no other, records its data files"
        " and generated tables",
    )
    dependencies = record.get("dependencies")
    require(isinstance(dependencies, dict), f"{path}: missing dependency checksums")
    for name, digest in dependencies.items():
        require(
            digest is None or (isinstance(digest, str) and re.fullmatch(r"[a-f0-9]{64}", digest)),
            f"{path}: expected a SHA-256 checksum, or null until crates.io serves it, for {name}",
        )
    return (sources if checkout else files), dependencies


def locked_names(packages, name):
    """Return the names that the lock file of a packaged crate holds.

    Cargo locks the development dependencies of the crate itself, and every
    normal and build dependency below it. It leaves out the development
    dependencies of a dependency, and an optional dependency that no feature
    of the workspace selects.
    """
    found = {dep["name"] for dep in packages[name]["dependencies"]}
    waiting = list(found)
    while waiting:
        dep = waiting.pop()
        if dep not in packages:
            continue
        for inner in packages[dep]["dependencies"]:
            if inner["kind"] == "dev" or inner["optional"]:
                continue
            if inner["name"] not in found and inner["name"] != name:
                found.add(inner["name"])
                waiting.append(inner["name"])
    found.discard(name)
    return found


def verify_dependencies(packages, releases, *, records=Path("provenance")):
    """Match the dependency list of each unreleased crate to its lock file.

    `releases` maps a library to its newest record in the registry snapshot. A
    crate whose version it records is released, and its inventory stays as it
    was. For any other crate, the inventory names every locked dependency. A
    dependency whose version the snapshot records must carry that checksum.
    Any other checksum is verified against crates.io when the crate is released.
    """
    for name, pkg in packages.items():
        if (releases.get(name) or {}).get("version") == pkg["version"]:
            continue
        record = records / f"{name}.json"
        _, reviewed = inventory(record, pkg, checkout=True)
        expected = locked_names(packages, name)
        missing = sorted(expected - reviewed.keys())
        extra = sorted(reviewed.keys() - expected)
        require(
            not missing and not extra,
            f"{record}: dependencies lack {missing}; list only {extra} out of the lock file",
        )
        for dep in expected:
            known = releases.get(dep) or {}
            if known.get("version") == packages[dep]["version"]:
                require(
                    reviewed[dep] == known["sha256"],
                    f"{record}: {dep} {known['version']} has checksum {known['sha256']}"
                    " in docs/registry.json",
                )


def verify_sources(pkg, paths, *, records=Path("provenance")):
    """Match the complete crate checkout to reviewed bytes, including tests."""
    name = pkg["name"]
    root = Path(pkg["manifest_path"]).parent
    record = records / f"{name}.json"
    reviewed, _ = inventory(record, pkg, checkout=True)
    texts = package_texts(name)
    actual = {}
    for path in paths:
        relative = path.relative_to(root).as_posix()
        if relative in texts:
            continue
        require(
            not path.is_symlink() and path.is_file(),
            f"{path}: expected a regular source file",
        )
        key = "Cargo.toml.orig" if relative == "Cargo.toml" else relative
        require(relative != "Cargo.toml.orig", f"{path}: reserved by Cargo")
        actual[key] = hashlib.sha256(path.read_bytes()).hexdigest()
    for license_name, digest in texts.items():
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


def verify_data(root, files=None):
    """Match every tracked data file to the inventories and return their paths.

    `files` names the files of the checkout that Git does not ignore. Without it every
    file below the data directory counts, as in a snapshot of the index.
    """
    recorded = {}
    for record in sorted((root / "provenance").glob("*.json")):
        for name, digest in json.loads(record.read_bytes()).get("data", {}).items():
            require(
                name.startswith(f"{DATA}/") and ".." not in name.split("/"),
                f"{record}: {name} is not in {DATA}",
            )
            path = root / name
            require(
                path.is_file()
                and not path.is_symlink()
                and hashlib.sha256(path.read_bytes()).hexdigest() == digest,
                f"{record}: {name} is missing or differs from its digest",
            )
            recorded[name] = digest
    found = (root / DATA).rglob("*") if files is None else files
    tracked = {
        path.relative_to(root).as_posix()
        for path in found
        if path.is_relative_to(root / DATA) and path.is_file()
    }
    unknown = sorted(tracked - recorded.keys())
    require(not unknown, f"{DATA}: no inventory records {unknown}")
    return recorded.keys()
