# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise a large JSON document outside the default build and test gates."""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scratch", type=Path, help="existing directory for the temporary file")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--bytes", type=int, default=(1 << 32) + (8 << 20), help="minimum input size")
    mode.add_argument("--throughput", action="store_true", help="measure event rates in memory")
    args = parser.parse_args()
    if args.bytes <= 0:
        parser.error("choose a positive byte count")
    root = Path(__file__).resolve().parents[1]
    package = json.dumps(str(root / "crates/thin-rust-json"), ensure_ascii=False)
    source = json.dumps(str(root / "crates/thin-rust-json/measurements/large_file.rs"), ensure_ascii=False)
    with tempfile.TemporaryDirectory(dir=args.scratch) as directory:
        folder = Path(directory)
        manifest = folder / "Cargo.toml"
        manifest.write_text(f"""[workspace]
[package]
name = "json-stream-check"
edition = "2024"
version = "0.0.0"
publish = false
[[bin]]
name = "json-stream-check"
path = {source}
[dependencies]
thin-rust-json = {{path = {package}}}
""", encoding="utf-8")
        if args.throughput:
            arguments = ["--throughput"]
        else:
            print(f"Writing and reading at least {args.bytes:,} bytes in {folder}", flush=True)
            arguments = [folder / "input.json", str(args.bytes)]
        subprocess.run([
            "cargo", "run", "--offline", "--release", "--manifest-path", manifest,
            "--", *arguments
        ], check=True)


if __name__ == "__main__":
    main()
