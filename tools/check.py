# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check repository licensing and the resolved Cargo workspace."""

import argparse
import hashlib
import json
import re
import subprocess
import tempfile
import tomllib
from collections import Counter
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


DEV_TOOLS = {"thin-rust-alloc-probe"}


# The one module of a shipped crate that may contain unsafe code, and only where
# that is the optimal way to do the task and the base path, which WebAssembly
# uses, does the same task without it. Every other shipped crate contains none.
KERNELS = {
    "thin-rust-crc32": "src/kernel.rs",
    "thin-rust-hex": "src/kernel.rs",
}


FORBID = "#![forbid(unsafe_code)]"
DENY = "#![deny(unsafe_code)]"
WASM_FREE = 'not(target_family = "wasm")'
COMMENTS = re.compile(r"(?:\s+|//[^\n]*|/\*.*?\*/)*", re.DOTALL)


# Comments, raw strings, strings and characters, none of which holds code.
OPAQUE = re.compile(
    r"""//[^\n]*|/\*.*?\*/|\b[bc]?r(#*)".*?"\1|"(?:\\.|[^"\\])*"|'(?:\\[^\n]+?|[^'\\\n])'""",
    re.DOTALL,
)


def starts_with(source, attribute):
    """Accept a crate root whose first item after comments is the attribute."""
    return source[COMMENTS.match(source).end() :].startswith(attribute)


# Attributes and macros that make another file part of the crate. The word alone
# also finds the macro where an import renames it.
OUTSIDE = re.compile(r"\binclude\b|#\s*!?\s*\[\s*(?:path\b|cfg_attr\b[^\]]*\bpath\s*=)")


def code_only(path, source):
    """Blank what is not code and keep every line where it is.

    Rust nests block comments and the patterns here do not, so a comment that
    opens another is refused.
    """
    for match in OPAQUE.finditer(source):
        require(
            not (match[0].startswith("/*") and "/*" in match[0][2:]),
            f"{path}:{source.count(chr(10), 0, match.start()) + 1}:"
            " do not open a block comment inside another",
        )
    return OPAQUE.sub(lambda match: re.sub(r"[^\n]", " ", match[0]), source)


def check_kernel(path, source, code):
    """Accept unsafe blocks alone, each directly below its safety comment."""
    lines = source.split("\n")
    for match in re.finditer(r"\bunsafe\b", code):
        row = code.count("\n", 0, match.start())
        require(
            code[match.end() :].lstrip().startswith("{"),
            f"{path}:{row + 1}: use unsafe blocks only",
        )
        above = row
        while above and lines[above - 1].lstrip().startswith("//"):
            above -= 1
        require(
            any(re.match(r"\s*// SAFETY: +\S", line) for line in lines[above:row]),
            f"{path}:{row + 1}: prove the unsafe block in a // SAFETY: comment above it",
        )


def check_unsafe(packages):
    """Keep unsafe code out of every shipped source but a declared kernel."""
    for name, pkg in packages.items():
        if name in DEV_TOOLS:
            continue
        kernel = KERNELS.get(name)
        library = None
        for target in pkg["targets"]:
            path = Path(target["src_path"])
            attribute = FORBID
            if kernel and "lib" in target["kind"]:
                library, attribute = path, DENY
            source = path.read_text(encoding="utf-8")
            code_only(path, source)
            require(
                starts_with(source, attribute),
                f"{path}: start this target of a shipped crate with {attribute}",
            )
        root = Path(pkg["manifest_path"]).parent
        if not kernel:
            for path in sorted(root.rglob("*.rs")):
                code = code_only(path, path.read_text(encoding="utf-8"))
                require(
                    not re.search(r"\bunsafe\b", code),
                    f"{path}: {name} has no kernel module and may hold no unsafe code",
                )
            continue
        module = root / kernel
        require(module.is_file(), f"{module}: missing kernel module")
        allowance = re.compile(
            r"#\[cfg_attr\(\s*(not\(\s*target_family\s*=\s*\))\s*,\s*expect\(\s*unsafe_code\s*,"
            r"\s*reason\s*=[\s,]*\)\s*,?\s*\)\]\s*mod\s+"
            + re.escape(module.stem)
            + r"\s*;"
        )
        for path in sorted(root.rglob("*.rs")):
            source = path.read_text(encoding="utf-8")
            code = code_only(path, source)
            require(
                not OUTSIDE.search(code),
                f"{path}: declare each module in its default file; include! and"
                " #[path] pull in a file that this check does not read",
            )
            if path == module:
                check_kernel(path, source, code)
            else:
                require(
                    not re.search(r"\bunsafe\b", code),
                    f"{path}: unsafe code belongs in {kernel}",
                )
            if path == library:
                require(
                    len(found := list(allowance.finditer(code))) == 1,
                    f"{path}: expect unsafe_code with a reason on mod {module.stem} alone,"
                    " outside WebAssembly",
                )
                require(
                    source[slice(*found[0].span(1))] == WASM_FREE,
                    f"{path}: keep the WebAssembly build free of unsafe code with {WASM_FREE}",
                )
                code = allowance.sub("", code)
            for attribute in (FORBID, DENY):
                code = code.replace(attribute, "", 1)
            require(
                not re.search(r"\bunsafe_code\b", code),
                f"{path}: only {library} may change the unsafe_code lint, for {kernel}",
            )


def check_kernel_list(packages):
    """Refuse a kernel declared for a crate that does not exist."""
    unknown = sorted(KERNELS.keys() - packages.keys())
    require(not unknown, f"tools/check.py: kernel of an unknown crate: {unknown}")


def check_dev_tool_edges(packages):
    """Refuse a normal or build dependency on a development tool."""
    for name, pkg in packages.items():
        for dep in pkg["dependencies"]:
            require(
                dep["kind"] == "dev" or dep["name"] not in DEV_TOOLS,
                f"{name}: {dep['name']} is a development tool; use a dev-dependency",
            )


SECTIONS = ("Automatic", "Opt-in", "Maximum throughput", "Minimum memory", "Trade-offs")
OPTIMIZE = "docs/HOW_TO_OPTIMIZE.md"
USES = "docs/THIN-RUST-FOR-FUN-AND-PROFIT.md"


def check_guides(root):
    """Require one optimization guide, one table row and one uses entry per crate."""
    crates = {}
    for manifest in sorted((root / "crates").glob("*/Cargo.toml")):
        name = tomllib.loads(manifest.read_text(encoding="utf-8"))["package"]["name"]
        crates[name] = manifest.parent
    problems = []
    rows = Counter()
    for line in (root / OPTIMIZE).read_text(encoding="utf-8").splitlines():
        row = line.strip()
        if not row.startswith("|") or row.startswith("| Package |") or not row.strip("| -:"):
            continue
        links = re.findall(r"\[[^]]+\]\(([^)]+)\)", row)
        if len(links) != 1:
            problems.append(f"{OPTIMIZE} needs one guide link per package row: {row}")
            continue
        rows[links[0]] += 1
    entries = Counter(
        re.findall(r"^### `([^`]+)`$", (root / USES).read_text(encoding="utf-8"), re.M)
    )
    for name, folder in crates.items():
        guide = folder / "OPTIMIZATIONS.md"
        target = f"../{guide.relative_to(root).as_posix()}"
        if rows.pop(target, 0) != 1:
            problems.append(f"{OPTIMIZE} needs exactly one row linking {target}")
        if entries.pop(name, 0) != 1:
            problems.append(f"{USES} needs exactly one '### `{name}`' entry")
        if not guide.is_file():
            problems.append(f"Missing {guide.relative_to(root)}")
            continue
        sections = Counter()
        for section in re.split(r"^## ", guide.read_text(encoding="utf-8"), flags=re.M)[1:]:
            heading, _, body = section.partition("\n")
            sections[heading.strip()] += 1 if body.strip() else 2
        for section in SECTIONS:
            if sections[section] != 1:
                problems.append(
                    f"{guide.relative_to(root)} needs one nonempty '## {section}' section"
                )
    problems += [f"{OPTIMIZE} links an unknown package guide: {t}" for t in sorted(rows)]
    problems += [f"{USES} describes an unknown crate: {name}" for name in sorted(entries)]
    require(not problems, "\n".join(problems))


def workspace():
    check_guides(Path.cwd())
    manifest = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]
    defaults = manifest["package"]
    require(
        defaults["license"] == CODE
        and defaults["rust-version"] == "1.98"
        and defaults["edition"] == "2024"
        and defaults["publish"] == ["crates-io"],
        "Cargo.toml: restore the workspace license, Rust version, edition and registry",
    )
    require(
        manifest["lints"]["rust"].get("unsafe_code") == "deny",
        "Cargo.toml: deny unsafe_code in the workspace lints",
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
            require(
                dep.get("path")
                and Path(dep["path"]) in folders
                and dep["name"] in packages
                and dep["source"] is None
                and dep["req"] != "*",
                f"{name}: use a versioned workspace dependency for {dep['name']}",
            )
            require(
                not dep["req"].startswith("="),
                f"{name}: require the lowest compatible version of {dep['name']}, not an exact one",
            )
    check_kernel_list(packages)
    check_unsafe(packages)
    check_dev_tool_edges(packages)
    if packages:
        graph = json.loads(subprocess.check_output(command))
        members = set(graph["workspace_members"])
        for node in graph["resolve"]["nodes"]:
            if node["id"] in members:
                for edge in node["deps"]:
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
