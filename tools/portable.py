# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Run each library's public example on native and freestanding WebAssembly.

A library with a `std` feature is also built without it for a target that
has no standard library. The example of a library with a hardware kernel runs
a second time in a WebAssembly build with vector instructions.
"""

import os
import subprocess

from check import KERNELS, workspace

TARGET = "wasm32-unknown-unknown"
CORE_ONLY = "wasm32v1-none"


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
        if name in KERNELS:
            flags = os.environ.get("RUSTFLAGS", "")
            vector = {"RUSTFLAGS": f"{flags} -C target-feature=+simd128".strip()}
            subprocess.run(
                [*command, "--target", TARGET],
                check=True,
                env=os.environ | runner | vector,
            )
        if "std" in packages[name]["features"]:
            subprocess.run(
                [
                    "cargo",
                    "check",
                    "--release",
                    "--locked",
                    "-p",
                    name,
                    "--lib",
                    "--no-default-features",
                    "--target",
                    CORE_ONLY,
                ],
                check=True,
            )
            subprocess.run(
                [
                    "cargo",
                    "test",
                    "--release",
                    "--locked",
                    "-p",
                    name,
                    "--no-default-features",
                ],
                check=True,
            )


if __name__ == "__main__":
    main()
