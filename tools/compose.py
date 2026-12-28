# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Run the guide as an independent, offline path consumer on both targets."""

import json
import os
import re
import subprocess
import tempfile
from pathlib import Path

from provenance import require


def run(root):
    page = (root / "docs/composition.md").read_text(encoding="utf-8")
    blocks = re.findall(r"^```rust\n(.*?)^```$", page, re.S | re.M)
    require(blocks and page.count("```") == len(blocks) * 2,
            "docs/composition.md: expected complete Rust code blocks")
    source = "\n".join(blocks)
    names = sorted(set(re.findall(r"\bthin_rust_[a-z0-9_]+(?=::)", source)))
    manifest = """[workspace]
[package]
name = "record-pipeline"
edition = "2024"
version = "0.0.0"
publish = false
[dependencies]
"""
    for name in names:
        package = name.replace("_", "-")
        path = root / "crates" / package
        require((path / "Cargo.toml").is_file(), f"missing example dependency {package}")
        manifest += f"{package} = {{ path = {json.dumps(str(path), ensure_ascii=False)} }}\n"
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        (folder / "src").mkdir()
        (folder / "Cargo.toml").write_text(manifest, encoding="utf-8")
        (folder / "src/main.rs").write_text(
            "#![forbid(unsafe_code)]\nfn main() -> Result<(), Box<dyn std::error::Error>> {\n"
            + source + "\nOk(())\n}\n", encoding="utf-8"
        )
        cmd = ["cargo", "run", "--offline", "--release", "--manifest-path", str(folder / "Cargo.toml")]
        # Share dependency builds with the checkout, including in CI.
        metadata = subprocess.check_output([
            "cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"
        ])
        env = os.environ | {"CARGO_TARGET_DIR": json.loads(metadata)["target_directory"]}
        subprocess.run(cmd, check=True, env=env)
        runner = {"CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER": "node tools/run-wasm.mjs"}
        subprocess.run([*cmd, "--locked", "--target", "wasm32-unknown-unknown"],
                       check=True, env=env | runner)


if __name__ == "__main__":
    run(Path.cwd())
