# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Run each library's public example on native and freestanding WebAssembly."""

import os
import subprocess

from check import workspace

TARGET = "wasm32-unknown-unknown"


def main():
    packages = workspace()
    if not packages:
        raise SystemExit("No library examples to execute yet.")
    runner = {"CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER": "node tools/run-wasm.mjs"}
    for name in sorted(packages):
        example = f"{name}-portable"
        command = [
            "cargo",
            "run",
            "--release",
            "--locked",
            "-p",
            name,
            "--example",
            example,
        ]
        subprocess.run(command, check=True)
        subprocess.run(
            [*command, "--target", TARGET], check=True, env=os.environ | runner
        )


if __name__ == "__main__":
    main()
