# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check repository licensing and the resolved Cargo workspace."""

import argparse
import ast
import hashlib
import json
import posixpath
import re
import subprocess
import sys
import tempfile
import tomllib
from collections import Counter
from pathlib import Path

import capabilities
from provenance import (
    CODE,
    DOCS,
    LICENSES,
    TABLES,
    package_license,
    require,
    source_license,
    spdx,
    verify_data,
    verify_dependencies,
    verify_sources,
)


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
        data = verify_data(Path(root))
        prose = []
        for relative in files:
            path = Path(root) / relative
            if str(relative) in LICENSES or str(relative) in data or path.is_symlink() or not path.exists():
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


DEV_TOOLS = {"thin-rust-alloc-probe", "thin-rust-testkit"}


# The one module of a shipped crate that may contain unsafe code, and only where
# that is the optimal way to do the task and the base path, which WebAssembly
# uses, does the same task without it. Every other shipped crate contains none.
# Beside the module stands the condition of the targets on which it holds unsafe
# code, as the library root states it. No condition admits WebAssembly.
KERNELS = {
    "thin-rust-zstd": (
        "src/kernel.rs",
        'all(target_arch = "x86_64", target_endian = "little")',
    ),
    "thin-rust-deflate": ("src/kernel.rs", 'all(target_arch = "x86_64", target_endian = "little")'),
    "thin-rust-allocation": (
        "src/kernel.rs",
        'all(not(target_family = "wasm"), not(thin_rust_allocation_base))',
    ),
    "thin-rust-aes": (
        "src/kernel.rs",
        'any(target_arch = "x86_64", all(target_arch = "aarch64", target_endian = "little"))',
    ),
    "thin-rust-blake3": (
        "src/kernel.rs",
        'any(target_arch = "x86_64", all(target_arch = "aarch64", target_endian = "little"))',
    ),
    "thin-rust-crc32": (
        "src/kernel.rs",
        'any(target_arch = "x86_64", all(target_arch = "aarch64", target_endian = "little"))',
    ),
    "thin-rust-fixed-hash": (
        "src/kernel.rs",
        'any(target_arch = "x86_64", all(target_arch = "aarch64", target_endian = "little"))',
    ),
    "thin-rust-hex": ("src/kernel.rs", 'not(target_family = "wasm")'),
    "thin-rust-par": ("src/kernel.rs", 'not(target_family = "wasm")'),
    "thin-rust-sha1": (
        "src/kernel.rs",
        'any(target_arch = "x86_64", all(target_arch = "aarch64", target_endian = "little"))',
    ),
    "thin-rust-sha2": (
        "src/kernel.rs",
        'any(target_arch = "x86_64", all(target_arch = "aarch64", target_endian = "little"))',
    ),
    # The targets on which a hosted job runs the tests of the crate.
    "thin-rust-stack": (
        "src/platform.rs",
        'all(not(target_family = "wasm"), any('
        'all(target_os = "linux", target_env = "gnu", target_pointer_width = "64",'
        ' any(target_arch = "x86_64", all(target_arch = "aarch64", target_endian = "little"))),'
        ' all(target_os = "macos", target_arch = "aarch64"),'
        ' all(windows, target_env = "msvc", target_vendor = "pc", target_arch = "x86_64")))',
    ),
}


FORBID = "#![forbid(unsafe_code)]"
DENY = "#![deny(unsafe_code)]"
COMMENTS = re.compile(r"(?:\s+|//[^\n]*|/\*.*?\*/)*", re.DOTALL)


# Comments, raw strings, strings and characters, none of which holds code.
OPAQUE = re.compile(
    r"""//[^\n]*|/\*.*?\*/|\b[bc]?r(#*)".*?"\1|"(?:\\.|[^"\\])*"|'(?:\\[^\n]+?|[^'\\\n])'""",
    re.DOTALL,
)


def tokens(condition):
    """Split a cfg condition, so that its layout does not count.

    A trailing comma of a list is layout. Every other byte is part of a token.
    """
    found = re.findall(r'"[^"]*"|\w+|[^\w\s]', condition)
    return [
        token
        for token, after in zip(found, [*found[1:], ""])
        if (token, after) != (",", ")")
    ]


def excludes_wasm(condition):
    """Tell whether a cfg condition is certain to be false on WebAssembly.

    Rust decodes a string and this reads its text, so a value is a plain string
    of lowercase letters, digits and underscores. A condition with another value,
    or with anything else that this does not read, is not certain.
    """
    rest = tokens(condition)

    def take(pattern):
        if not rest or not re.fullmatch(pattern, rest[0]):
            raise ValueError(condition)
        return rest.pop(0)

    def read():
        """Tell whether the next part is certain to be false, and to be true."""
        name = take(r"[a-z_][a-z0-9_]*")
        if rest[:1] == ["="]:
            take("=")
            value = take(r'"[a-z0-9_]+"')
            family = name == "target_family" and value == '"wasm"'
            arch = name == "target_arch" and not value.startswith('"wasm')
            return arch, family
        if rest[:1] != ["("]:
            return False, False
        take(r"\(")
        parts = []
        while rest[:1] != [")"]:
            if parts:
                take(",")
            parts.append(read())
        take(r"\)")
        never, always = zip(*parts) if parts else ((), ())
        if name == "not" and len(parts) == 1:
            return always[0], never[0]
        if name == "all":
            return any(never), all(always)
        if name == "any":
            return all(never), any(always)
        raise ValueError(condition)

    try:
        never, _ = read()
    except ValueError:
        return False
    return never and not rest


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
    """Accept unsafe code with its proof or its contract directly above it.

    A block and an implementation prove themselves in a safety comment. So does
    an extern block, which declares platform functions: its comment proves the
    declared signatures. A function, with or without a stated calling
    convention, states what its caller must hold in a `# Safety` section. A
    naked function is such a function, and its attribute stands directly above
    that section. A type of a pointer to such a function runs nothing and
    needs neither.
    """
    lines = source.split("\n")
    for match in re.finditer(r"\bunsafe\b", code):
        row = code.count("\n", 0, match.start())
        after = code[match.end() :].lstrip()
        if re.match(r"(?:extern\b\s*)?fn\s*\(", after):
            continue
        naked = re.match(r"\(\s*naked\s*\)\s*\]\s*", after)
        if naked:
            require(
                re.match(r"unsafe\s+(?:extern\b\s*)?fn\s+\w", after[naked.end() :]),
                f"{path}:{row + 1}: make a naked function an unsafe function with its contract",
            )
            continue
        contract = re.match(r"(?:extern\b\s*)?fn\s+\w", after)
        require(
            contract or re.match(r"(?:extern\b\s*)?\{|impl\b", after),
            f"{path}:{row + 1}: use unsafe blocks, functions and implementations only",
        )
        above = row
        while above and lines[above - 1].lstrip().startswith("//"):
            above -= 1
        comment = lines[above:row]
        if contract:
            heads = [at for at, line in enumerate(comment) if re.fullmatch(r"\s*/// # Safety", line)]
            require(
                any(re.match(r"\s*/// (?!#)\S", line) for at in heads for line in comment[at + 1 : at + 2]),
                f"{path}:{row + 1}: state the contract of the unsafe function under"
                " /// # Safety directly above it",
            )
            continue
        require(
            any(re.match(r"\s*// SAFETY: +\S", line) for line in comment),
            f"{path}:{row + 1}: prove the unsafe code in a // SAFETY: comment above it",
        )


def check_unsafe(packages):
    """Keep unsafe code out of every shipped source but a declared kernel."""
    for name, pkg in packages.items():
        if name in DEV_TOOLS:
            continue
        kernel, condition = KERNELS.get(name, (None, None))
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
            r"#\[cfg_attr\(\s*([^\[\]]*?)\s*,\s*expect\(\s*unsafe_code\s*,"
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
                    f" under {condition}",
                )
                require(
                    tokens(source[slice(*found[0].span(1))]) == tokens(condition),
                    f"{path}: keep every other target free of unsafe code with {condition}",
                )
                code = allowance.sub("", code)
            for attribute in (FORBID, DENY):
                code = code.replace(attribute, "", 1)
            require(
                not re.search(r"\bunsafe_code\b", code),
                f"{path}: only {library} may change the unsafe_code lint, for {kernel}",
            )


def check_kernel_list(packages):
    """Refuse a kernel of an unknown crate or one that WebAssembly would have."""
    unknown = sorted(KERNELS.keys() - packages.keys())
    require(not unknown, f"tools/check.py: kernel of an unknown crate: {unknown}")
    for name, (_, condition) in KERNELS.items():
        require(
            excludes_wasm(condition),
            f"tools/check.py: the kernel condition of {name} may include WebAssembly: {condition}",
        )


def check_dev_tool_edges(packages):
    """Refuse a normal or build dependency on a development tool."""
    for name, pkg in packages.items():
        for dep in pkg["dependencies"]:
            require(
                dep["kind"] == "dev" or dep["name"] not in DEV_TOOLS,
                f"{name}: {dep['name']} is a development tool; use a dev-dependency",
            )


def lowest(requirement):
    """Give the lowest version of a caret requirement as numbers, or none."""
    found = re.fullmatch(r"\^?(\d+)\.(\d+)\.(\d+)", requirement)
    return tuple(map(int, found.groups())) if found else None


TABLES_OF_DEPENDENCIES = ("dependencies", "dev-dependencies", "build-dependencies")


def check_inherited(path, data, members):
    """Refuse a member's entry for a member that does not inherit the workspace's.

    An entry that states its own version or path passes `check_requirements`
    when the version agrees, and can differ in its default features.
    """
    holders = [data, *data.get("target", {}).values()]
    for holder in holders:
        for table in TABLES_OF_DEPENDENCIES:
            for key, entry in holder.get(table, {}).items():
                package = entry.get("package", key) if isinstance(entry, dict) else key
                require(
                    package not in members
                    or (isinstance(entry, dict) and entry.get("workspace") is True),
                    f"{path}: inherit {package} in {table} with workspace = true",
                )


def check_requirements(packages, declared):
    """Refuse a member's requirement of a member that differs from the workspace's.

    The workspace states each internal requirement once and every member
    inherits it. A member that needs a later addition raises that one floor.
    """
    for name, pkg in packages.items():
        for dep in pkg["dependencies"]:
            if dep["name"] not in packages:
                continue
            entry = declared.get(dep["name"])
            require(
                entry is not None,
                f"Cargo.toml: declare {dep['name']} in workspace.dependencies for {name}",
            )
            common = entry if isinstance(entry, str) else entry.get("version")
            require(
                common is not None,
                f"Cargo.toml: state a version for {dep['name']} in workspace.dependencies",
            )
            stated, least = lowest(dep["req"]), lowest(common)
            require(
                stated is not None and stated == least,
                f"{name}: requires {dep['name']} {dep['req']}, and the workspace"
                f" requires {common}; inherit the requirement from the workspace",
            )


# The outside packages that tests, benchmarks and repository tools may use, each
# approved by name. An approval covers one package and none of its dependencies.
APPROVED = frozenset()

# The registry that the fuzz crate's outside packages come from.
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"

# The outside packages that a fuzz crate may use, and nothing else: libfuzzer-sys
# and every package its lock file resolves for it. A fuzz crate lives at
# crates/<name>/fuzz, sets publish = false and joins no workspace, so no member,
# library or published crate reaches these packages.
FUZZ_APPROVED = frozenset(
    {
        "arbitrary",
        "cc",
        "cfg-if",
        "find-msvc-tools",
        "getrandom",
        "jobserver",
        "libc",
        "libfuzzer-sys",
        "r-efi",
        "shlex",
    }
)


def is_fuzz_manifest(path):
    """Return whether a manifest is a fuzz crate's, at crates/<name>/fuzz/Cargo.toml."""
    parts = Path(path).parts
    return (
        len(parts) == 4
        and parts[0] == "crates"
        and parts[2] == "fuzz"
        and parts[3] == "Cargo.toml"
    )


def check_fuzz_crates(paths):
    """Refuse a fuzz crate that is published, joins a workspace or uses a package
    that FUZZ_APPROVED does not name, in its manifest or in its lock file.
    """
    for path in paths:
        if not is_fuzz_manifest(path):
            continue
        data = tomllib.loads(Path(path).read_text(encoding="utf-8"))
        require(
            data.get("package", {}).get("publish") is False,
            f"{path}: a fuzz crate sets publish = false",
        )
        require(
            "workspace" in data,
            f"{path}: a fuzz crate has its own workspace table, so it joins no workspace",
        )
        require(
            "patch" not in data and "replace" not in data,
            f"{path}: a fuzz crate takes no [patch] or [replace] table",
        )
        declared = set()
        for spec_path, spec in fuzz_dependency_specs(data):
            name = spec.get("package", spec_path[-1]) if isinstance(spec, dict) else spec_path[-1]
            declared.add(name)
            if isinstance(spec, dict) and "path" in spec:
                # A local dependency is the workspace crate of that name, and no other.
                target = posixpath.normpath(posixpath.join(Path(path).parent.as_posix(), spec["path"]))
                require(
                    target == f"crates/{name}",
                    f"{path}: {name} is a path dependency outside crates/{name}",
                )
                continue
            require(
                not isinstance(spec, dict) or not {"git", "registry", "registry-index"} & spec.keys(),
                f"{path}: {name} names a git or alternative registry source",
            )
            require(
                name in FUZZ_APPROVED,
                f"{path}: {name} is an outside package that FUZZ_APPROVED does not name",
            )
        lock = Path(path).with_name("Cargo.lock")
        require(lock.is_file(), f"{path}: a fuzz crate commits its Cargo.lock")
        lock_data = tomllib.loads(lock.read_text(encoding="utf-8"))
        roots = [
            package
            for package in lock_data.get("package", [])
            if package["name"] == data["package"]["name"] and "source" not in package
        ]
        require(len(roots) == 1, f"{lock}: lists its fuzz crate once, without a source")
        listed = {entry.split()[0] for entry in roots[0].get("dependencies", [])}
        require(
            listed == declared,
            f"{lock}: does not resolve {path}; its direct dependencies differ from the"
            " manifest, so refresh the lock file",
        )
        for package in lock_data.get("package", []):
            if package is roots[0]:
                continue
            if "source" in package:
                require(
                    package["source"] == CRATES_IO and package["name"] in FUZZ_APPROVED,
                    f"{lock}: outside package {package['name']} {package['version']}"
                    " from a source other than crates.io, or one that FUZZ_APPROVED"
                    " does not name",
                )
            else:
                require(
                    Path("crates", package["name"], "Cargo.toml").is_file(),
                    f"{lock}: {package['name']} has no source and is no crate of this"
                    " repository",
                )


def fuzz_dependency_specs(data):
    """Yield (table path, spec) for every dependency of a fuzz manifest, in the
    normal, development and build tables, at the top level and under [target].
    """
    for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
        for name, spec in data.get(kind, {}).items():
            yield (kind, name), spec
    for target, body in data.get("target", {}).items():
        for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
            for name, spec in body.get(kind, {}).items():
                yield (target, kind, name), spec


def check_outside_edges(packages, folders):
    """Refuse an outside package in every declared dependency of every crate.

    Each member is published, so its normal and build dependencies, which hold
    the procedural macros, are other members without exception.
    """
    for name, pkg in packages.items():
        for dep in pkg["dependencies"]:
            if (
                dep.get("path")
                and Path(dep["path"]) in folders
                and dep["name"] in packages
                and dep["source"] is None
            ):
                continue
            kind = {None: "normal", "dev": "development"}.get(dep["kind"], dep["kind"])
            require(
                kind == "development",
                f"{name}: outside package {dep['name']} is a {kind} dependency;"
                " a published crate depends on thin-rust crates alone",
            )
            require(
                dep["name"] in APPROVED,
                f"{name}: outside package {dep['name']} is a {kind} dependency"
                " that APPROVED in tools/check.py does not name",
            )


def check_lock(packages, lock):
    """Refuse an outside package that reaches the lock file by any way."""
    for package in lock.get("package", []):
        name = package["name"]
        require(
            (name in packages and "source" not in package) or name in APPROVED,
            f"Cargo.lock: outside package {name} {package['version']} is locked,"
            " and APPROVED in tools/check.py does not name it",
        )


# A Rust source file, written or generated, has fewer lines than this.
SOURCE_LINES = 5000


def check_source_lines(paths):
    """Refuse a Rust source file of `SOURCE_LINES` lines or more."""
    for path in paths:
        if path.suffix == ".rs":
            lines = len(path.read_bytes().splitlines())
            require(
                lines < SOURCE_LINES,
                f"{path}: {lines} lines; keep a source file under {SOURCE_LINES}",
            )


def check_manifests(paths):
    """Refuse a manifest that the workspace checks would not read: only the root,
    a crate's own manifest and a fuzz crate's manifest, which check_fuzz_crates reads.
    """
    for path in paths:
        parts = path.parts
        require(
            path.name != "Cargo.toml"
            or len(parts) == 1
            or (len(parts) == 3 and parts[0] == "crates")
            or is_fuzz_manifest(path),
            f"{path}: a manifest belongs in the repository root or in a crate under crates/",
        )


PYTHON = (".py", ".pyw")
JAVASCRIPT = (".js", ".mjs", ".cjs", ".jsx", ".ts", ".mts", ".cts", ".tsx")
# A string, which may hold the start of a comment, or a comment.
SCRIPT_TEXT = re.compile(
    r""""(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`|//[^\n]*|/\*.*?\*/""",
    re.DOTALL,
)


def script_kind(path):
    """Give the suffixes of the language of a script, or none.

    A file without a suffix states its language in its first line.
    """
    if path.suffix:
        return next((kind for kind in (PYTHON, JAVASCRIPT) if path.suffix in kind), None)
    with path.open("rb") as file:
        first = file.readline(256)
    if first.startswith(b"#!"):
        if re.search(rb"\b(?:python|pypy|uv\b)", first):
            return PYTHON
        if re.search(rb"\b(?:node|deno|bun)\b", first):
            return JAVASCRIPT
    return None


def check_imports(paths):
    """Refuse an outside package in the imports of the Python and JavaScript files.

    TypeScript counts as JavaScript. A Python file may import the standard
    library and the files beside it, and a JavaScript file the modules of Node.js
    and files by relative path. The check reads the names that `import`, `from`
    and `require` are given as they stand. A package loaded by a computed name,
    as with `importlib.import_module` or a function of another name from
    `createRequire`, passes unseen.
    """
    beside = {}
    for path in paths:
        if path.suffix == ".py":
            beside.setdefault(path.parent, set()).add(path.stem)
    for path in paths:
        names = []
        kind = script_kind(path)
        if kind == PYTHON:
            for node in ast.walk(ast.parse(path.read_bytes())):
                if isinstance(node, ast.Import):
                    names += [alias.name.partition(".")[0] for alias in node.names]
                elif isinstance(node, ast.ImportFrom) and not node.level:
                    names.append(node.module.partition(".")[0])
            known = sys.stdlib_module_names | beside.get(path.parent, set())
            names = [name for name in names if name not in known]
        elif kind == JAVASCRIPT:
            source = SCRIPT_TEXT.sub(
                lambda match: " " if match[0].startswith("/") else match[0],
                path.read_text(encoding="utf-8"),
            )
            names = re.findall(
                r"""\b(?:from|import|require)\s*\(?\s*(?:"|'|`)([^"'`]+)""", source
            )
            names = [name for name in names if not name.startswith(("node:", "./", "../"))]
        for name in names:
            require(
                name in APPROVED,
                f"{path}: outside package {name} is a tool dependency"
                " that APPROVED in tools/check.py does not name",
            )


def check_license(path, name, stated):
    """Require the terms of the workspace, or those of a crate with Unicode tables."""
    if package_license(name) == TABLES:
        require(stated == TABLES, f"{path}: state package.license as {TABLES}")
    else:
        require(
            stated == {"workspace": True},
            f"{path}: inherit package.license from the workspace",
        )


SECTIONS = ("Resources", "Automatic", "Opt-in", "Maximum throughput", "Minimum memory", "Trade-offs")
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
        and defaults["rust-version"] == "1.101.0"
        and defaults["edition"] == "2024"
        and defaults["publish"] == ["crates-io"],
        "Cargo.toml: restore the workspace license, Rust version, edition and registry",
    )
    require(
        manifest["lints"]["rust"].get("unsafe_code") == "deny",
        "Cargo.toml: deny unsafe_code in the workspace lints",
    )
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--no-deps"]
    metadata = json.loads(subprocess.check_output(command))
    packages = {p["name"]: p for p in metadata["packages"]}
    folders = {Path(p["manifest_path"]).parent for p in packages.values()}
    check_outside_edges(packages, folders)
    for file in Path("crates").rglob("Cargo.toml"):
        if is_fuzz_manifest(file):
            continue
        require(file.resolve().parent in folders, f"{file}: missing workspace member")
    for name, pkg in packages.items():
        path = Path(pkg["manifest_path"])
        data = tomllib.loads(path.read_text())
        require(
            name.startswith("thin-rust-")
            and path.parent.parent == Path.cwd() / "crates",
            f"{name}: expected a thin-rust package under crates/",
        )
        check_license(path, name, data["package"].get("license"))
        for key in ("edition", "rust-version", "repository", "publish"):
            require(
                data["package"].get(key) == {"workspace": True},
                f"{path}: inherit package.{key} from the workspace",
            )
        require(
            data.get("lints") == {"workspace": True}, f"{path}: inherit workspace lints"
        )
        check_inherited(path, data, packages)
        require(
            any(
                "lib" in target["kind"] or "proc-macro" in target["kind"]
                for target in pkg["targets"]
            ),
            f"{name}: expected a library",
        )
        for dep in pkg["dependencies"]:
            require(
                dep["req"] != "*",
                f"{name}: use a versioned workspace dependency for {dep['name']}",
            )
            require(
                not dep["req"].startswith("="),
                f"{name}: require the lowest compatible version of {dep['name']}, not an exact one",
            )
    check_requirements(packages, manifest.get("dependencies", {}))
    check_kernel_list(packages)
    check_unsafe(packages)
    check_dev_tool_edges(packages)
    check_lock(packages, tomllib.loads(Path("Cargo.lock").read_text(encoding="utf-8")))
    files = git_files("ls-files", "--cached", "--others", "--exclude-standard")
    files = [path for path in files if path.is_file()]
    check_manifests(files)
    check_source_lines(files)
    check_fuzz_crates(files)
    check_imports(files)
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
    capabilities.check(packages, KERNELS)
    verify_dependencies(packages, json.loads(capabilities.SNAPSHOT.read_bytes()))
    files = git_files("ls-files", "--cached", "--others", "--exclude-standard")
    for pkg in packages.values():
        root = Path(pkg["manifest_path"]).parent
        sources = (
            path for path in map(Path.absolute, files) if path.is_relative_to(root)
        )
        verify_sources(pkg, sources)
    verify_data(Path.cwd(), map(Path.absolute, files))
    licenses = {
        path.absolute(): source_license(name, path.absolute().relative_to(root).as_posix())
        for name, root in (
            (name, Path(pkg["manifest_path"]).parent) for name, pkg in packages.items()
        )
        for path in files
        if path.absolute().is_relative_to(root)
    }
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
        ) or path.name in ("pre-commit", "Makefile", "raf.ttl"):
            spdx(path, path.read_bytes(), licenses.get(path.absolute(), CODE))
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
