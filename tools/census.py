# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Enforce duplication checks in the Rust libraries."""

import argparse
import shutil
import subprocess
import tempfile
from pathlib import Path

CENSUS = "cargo-raf-census"
VERSION = "0.10.1"
STRICT = "--require-module-paths-in-package"


def require_version(reported):
    """Refuse any Census other than the pinned release."""
    if reported is None or reported.strip() != f"{CENSUS} {VERSION}":
        raise SystemExit(
            f"Install with cargo install {CENSUS} --locked --version '={VERSION}'"
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--shrink", action="store_true", help="record removed debt only"
    )
    args = parser.parse_args()
    require_version(
        subprocess.check_output([CENSUS, "--version"], text=True)
        if shutil.which(CENSUS)
        else None
    )
    subprocess.run([CENSUS, "self-test"], check=True)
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


if __name__ == "__main__":
    main()
