# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check repository licensing and the resolved Cargo workspace."""

import argparse
import hashlib
import json
import subprocess
import tempfile
import tomllib
from pathlib import Path

from provenance import CODE, DOCS, LICENSES, require, spdx, verify_sources


def git_files(*args):
    paths = subprocess.check_output(["git", *args, "-z"]).decode().split("\0")
    return [Path(path) for path in paths if path]


def staged_sources(snapshot):
    """Use only files from the index, including any excluded from publication."""
    for manifest in (snapshot / "crates").glob("*/Cargo.toml"):
        package = tomllib.loads(manifest.read_text(encoding="utf-8"))["package"]
        paths = (
            p for p in manifest.parent.rglob("*") if not p.is_dir() or p.is_symlink()
        )
        verify_sources(
            {**package, "manifest_path": manifest},
            paths,
            records=snapshot / "provenance",
        )


def staged():
    files = git_files("diff", "--cached", "--name-only", "--diff-filter=ACDMR")
    if not files:
        return
    # Resolve prose and its relative links against the same index snapshot.
    with tempfile.TemporaryDirectory() as root:
        subprocess.run(
            ["git", "checkout-index", "--all", f"--prefix={root}/"], check=True
        )
        staged_sources(Path(root))
        prose = []
        for relative in files:
            path = Path(root) / relative
            if str(relative) in LICENSES or path.is_symlink() or not path.exists():
                continue
            if path.suffix == ".png":
                with path.open("rb") as image:
                    require(
                        image.read(8) == b"\x89PNG\r\n\x1a\n",
                        f"{relative}: invalid PNG signature",
                    )
                continue
            prose.append(path)
        if prose:
            subprocess.run(["text-check", "--root", root, *prose], check=True)
            subprocess.run(["prose-check", *prose], check=True)


def workspace():
    manifest = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]
    defaults = manifest["package"]
    require(
        defaults["license"] == CODE
        and defaults["rust-version"] == "1.98"
        and defaults["edition"] == "2024"
        and defaults["publish"] == ["crates-io"],
        "Cargo.toml: restore the workspace license, Rust version, edition and registry",
    )
    command = ["cargo", "metadata", "--locked", "--format-version", "1"]
    metadata = json.loads(subprocess.check_output([*command, "--no-deps"]))
    packages = {p["name"]: p for p in metadata["packages"]}
    folders = {Path(p["manifest_path"]).parent for p in packages.values()}
    for file in Path("crates").rglob("Cargo.toml"):
        require(file.resolve().parent in folders, f"{file}: missing workspace member")
    for name, pkg in packages.items():
        path = Path(pkg["manifest_path"])
        data = tomllib.loads(path.read_text())
        require(
            name.startswith("thin-rust-")
            and path.parent.parent == Path.cwd() / "crates",
            f"{name}: expected a thin-rust package under crates/",
        )
        for key in ("license", "edition", "rust-version", "repository", "publish"):
            require(
                data["package"].get(key) == {"workspace": True},
                f"{path}: inherit package.{key} from the workspace",
            )
        require(
            data.get("lints") == {"workspace": True}, f"{path}: inherit workspace lints"
        )
        require(
            any(
                "lib" in target["kind"] or "proc-macro" in target["kind"]
                for target in pkg["targets"]
            ),
            f"{name}: expected a library",
        )
        for dep in pkg["dependencies"]:
            if dep["kind"] == "dev":
                continue
            require(
                dep.get("path")
                and Path(dep["path"]) in folders
                and dep["name"] in packages
                and dep["source"] is None
                and dep["req"] != "*",
                f"{name}: use a versioned workspace dependency for {dep['name']}",
            )
    if packages:
        graph = json.loads(subprocess.check_output(command))
        members = set(graph["workspace_members"])
        for node in graph["resolve"]["nodes"]:
            if node["id"] in members:
                for edge in node["deps"]:
                    if any(kind["kind"] != "dev" for kind in edge["dep_kinds"]):
                        require(
                            edge["pkg"] in members,
                            f"external dependency: {edge['pkg']}",
                        )
    return packages


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--staged", action="store_true", help="check prose in staged paths"
    )
    if parser.parse_args().staged:
        staged()
        return
    for path, expected in LICENSES.items():
        require(
            hashlib.sha256(Path(path).read_bytes()).hexdigest() == expected,
            f"{path}: license text differs from the reviewed copy",
        )
    packages = workspace()
    files = git_files("ls-files", "--cached", "--others", "--exclude-standard")
    for pkg in packages.values():
        root = Path(pkg["manifest_path"]).parent
        sources = (
            path for path in map(Path.absolute, files) if path.is_relative_to(root)
        )
        verify_sources(pkg, sources)
    for path in files:
        if not path.is_file():
            continue
        if (
            path.suffix in (".md", ".cff")
            or ".github/ISSUE_TEMPLATE" in path.as_posix()
        ):
            spdx(path, path.read_bytes(), DOCS)
        elif path.suffix in (
            ".rs",
            ".toml",
            ".py",
            ".mjs",
            ".sh",
            ".yml",
            ".yaml",
        ) or path.name in ("pre-commit", "Makefile"):
            spdx(path, path.read_bytes(), CODE)
        if path.suffix == ".rs":
            require(
                any(
                    path.resolve().is_relative_to(Path(p["manifest_path"]).parent)
                    for p in packages.values()
                ),
                f"{path}: source outside a declared crate",
            )
    print(f"Verified workspace policy for {len(packages)} Rust packages.")


if __name__ == "__main__":
    main()
