# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check duplication, provider definitions and dependency resolution with Census."""

import argparse
import re
import shutil
import subprocess
import tempfile
import time
import tomllib
from pathlib import Path

CENSUS = "cargo-raf-census"
VERSION = "0.12.0"
STRICT = "--require-module-paths-in-package"
DONORS = Path("census-donors.toml")
REVISION = re.compile(r"[0-9a-f]{40}")
REPORT = "https://blackcatinformatics.ca/raf/report/1#"
FORM = "6"
RDF_TYPE = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type"
INTEGER = "http://www.w3.org/2001/XMLSchema#integer"
HEADER = re.compile(rf"<([^>]*)> <{RDF_TYPE}> <{re.escape(REPORT)}ReferenceMatches> \.")
CONSUMER = re.compile(rf"<[^>]*> <{re.escape(REPORT)}consumer> <([^>]*)> \.")
PACKAGE = re.compile(rf'<([^>]*)> <{re.escape(REPORT)}package> "([^"\\]*)" \.')


def require_version(reported):
    """Refuse any Census other than the pinned release."""
    if reported is None or reported.strip() != f"{CENSUS} {VERSION}":
        raise SystemExit(
            f"Install with cargo install {CENSUS} --locked --version '={VERSION}'"
        )


def read_donors(text):
    """Return each donor's retirement revision and retired crates."""
    donors = tomllib.loads(text)
    for name, donor in donors.items():
        revision = donor.get("revision") if isinstance(donor, dict) else None
        crates = donor.get("crates") if isinstance(donor, dict) else None
        if not isinstance(revision, str) or not REVISION.fullmatch(revision):
            raise SystemExit(f"{DONORS}: {name}.revision must be a full commit ID")
        if (
            not isinstance(crates, list)
            or not crates
            or not all(isinstance(crate, str) for crate in crates)
            or set(donor) != {"revision", "crates"}
        ):
            raise SystemExit(
                f"{DONORS}: {name} needs revision and a nonempty crates list only"
            )
    return donors


def retired_copies(report, crates):
    """Return the workspace units of retired crates that the donor still holds.

    Refuse a report that is not a comparison in the known form, so that a
    changed report cannot read as a donor without copies.
    """
    lines = report.splitlines()
    roots = [match[1] for line in lines if (match := HEADER.fullmatch(line))]
    if len(roots) != 1:
        raise SystemExit("The comparison is not one ReferenceMatches report")
    form = f'<{roots[0]}> <{REPORT}reportForm> "{FORM}"^^<{INTEGER}> .'
    if form not in lines:
        raise SystemExit(f"The comparison is not in report form {FORM}")
    consumers = set()
    packages = {}
    for line in lines:
        if f"<{REPORT}consumer>" in line:
            match = CONSUMER.fullmatch(line)
            if match is None:
                raise SystemExit(f"Unreadable consumer in the comparison: {line}")
            consumers.add(match[1])
        elif f"<{REPORT}package>" in line:
            match = PACKAGE.fullmatch(line)
            if match is None:
                raise SystemExit(f"Unreadable package in the comparison: {line}")
            packages[match[1]] = match[2]
    witnesses = sum(f"<{REPORT}witness>" in line for line in lines)
    stated = sum(f"<{REPORT}consumer>" in line for line in lines)
    if witnesses != stated:
        raise SystemExit(
            f"The comparison has {witnesses} witnesses and {stated} consumers"
        )
    unknown = sorted(consumers - packages.keys())
    if unknown:
        raise SystemExit(f"The comparison names no package for {unknown[0]}")
    return sorted(
        unit.rpartition("#unit/")[2] for unit in consumers if packages[unit] in crates
    )


def check_donors():
    """Fail when a donor still holds a body of a crate it has retired."""
    for name, donor in read_donors(DONORS.read_text(encoding="utf-8")).items():
        for crate in donor["crates"]:
            if not (Path("crates") / crate / "Cargo.toml").is_file():
                raise SystemExit(f"{DONORS}: {name} lists {crate}, not a crate here")
        report = subprocess.run(
            [
                CENSUS,
                "reference-matches",
                "--reference-repo",
                f"../{name}",
                "--reference-pin-file",
                DONORS,
                "--reference-pin-key",
                f"{name}.revision",
            ],
            check=True,
            stdout=subprocess.PIPE,
            text=True,
        ).stdout
        copies = retired_copies(report, set(donor["crates"]))
        if copies:
            listed = "\n".join(f"  {copy}" for copy in copies)
            raise SystemExit(
                f"{name} at {donor['revision']} still holds {len(copies)} bodies "
                f"of crates it has retired:\n{listed}"
            )


def refresh_dependencies():
    """Capture the local-only workspace without changing its lock or publishing partial evidence."""
    snapshot = Path("raf-deps-snapshot.ttl")
    inputs = subprocess.check_output([CENSUS, "deps", "input-id"], text=True).strip()
    with tempfile.TemporaryDirectory(dir=".") as directory:
        log = Path(directory) / "cargo.log"
        with log.open("wb") as output:
            result = subprocess.run(
                ["cargo", "update", "--offline", "--dry-run", "--verbose", "--color", "never"],
                stdout=output,
                stderr=subprocess.STDOUT,
            )
        if result.returncode:
            diagnostic = log.read_text(encoding="utf-8", errors="replace")
            raise SystemExit(f"Cargo dry run failed ({result.returncode}): {diagnostic}")
        candidate = Path(directory) / snapshot.name
        with candidate.open("wb") as output:
            subprocess.run(
                [
                    CENSUS, "deps", "snapshot", "--input-id", inputs,
                    "--captured", str(int(time.time())), "--cargo", f".={log}",
                ],
                stdout=output,
                check=True,
            )
        candidate.replace(snapshot)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--shrink", action="store_true", help="record removed debt only")
    action.add_argument("--refresh-deps", action="store_true", help="capture Cargo resolution")
    action.add_argument("--version-only", action="store_true", help="check the release pin only")
    args = parser.parse_args()
    require_version(
        subprocess.check_output([CENSUS, "--version"], text=True)
        if shutil.which(CENSUS)
        else None
    )
    if args.version_only:
        return
    if args.refresh_deps:
        refresh_dependencies()
        return
    subprocess.run([CENSUS, "self-test"], check=True)
    subprocess.run([CENSUS, "deps", "validate-provider"], check=True)
    subprocess.run([CENSUS, "deps", "check"], check=True)
    with tempfile.TemporaryDirectory(prefix="thin-rust-census-") as directory:
        evidence = Path(directory) / "production.ttl"
        subprocess.run(
            [CENSUS, "lint-capture", "--trust-lints", "--out", evidence], check=True
        )
        if args.shrink:
            if not Path("census-debt.ttl").is_file():
                raise SystemExit("Restore census-debt.ttl before shrinking")
            subprocess.run([CENSUS, "debt", "--write", STRICT], check=True)
        subprocess.run(
            [CENSUS, "check", STRICT, "--lint-evidence", evidence], check=True
        )
    check_donors()


if __name__ == "__main__":
    main()
