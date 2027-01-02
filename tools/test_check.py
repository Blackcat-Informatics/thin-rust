# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the crate guide check on a small checkout."""

import contextlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import check


class CrateGuides(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        crate = self.root / "crates/thin-rust-a"
        crate.mkdir(parents=True)
        (self.root / "docs").mkdir()
        (crate / "Cargo.toml").write_text('[package]\nname = "thin-rust-a"\n')
        self.guide = crate / "OPTIMIZATIONS.md"
        self.content = "".join(f"## {name}\n\nDetails.\n\n" for name in check.SECTIONS)
        self.guide.write_text(self.content)
        target = "../crates/thin-rust-a/OPTIMIZATIONS.md"
        self.row = "| a | [Guide]" + f"({target}) |\n"
        self.table = self.root / check.OPTIMIZE
        self.table.write_text("| Package | First choice |\n| --- | --- |\n" + self.row)
        self.uses = self.root / check.USES
        self.uses.write_text("## Crates\n\n### `thin-rust-a`\n\nText.\n")

    def refused(self, reason):
        with self.assertRaisesRegex(SystemExit, reason):
            check.check_guides(self.root)

    def test_complete_crate_passes_and_a_missing_guide_fails(self):
        check.check_guides(self.root)
        self.guide.unlink()
        self.refused("Missing crates/thin-rust-a/OPTIMIZATIONS.md")

    def test_table_must_match_crates(self):
        header = self.table.read_text().replace(self.row, "")
        for rows, reason in (
            ("", "exactly one row"),
            (self.row * 2, "exactly one row"),
            (self.row + self.row.replace("thin-rust-a", "thin-rust-b"), "unknown package guide"),
            ("| a | none |\n", "one guide link"),
        ):
            with self.subTest(rows=rows):
                self.table.write_text(header + rows)
                self.refused(reason)

    def test_empty_missing_or_duplicate_section(self):
        one = "## Opt-in\n\nDetails.\n\n"
        for section in ("", "## Opt-in\n\n", one * 2):
            with self.subTest(section=section):
                self.guide.write_text(self.content.replace(one, section))
                self.refused("## Opt-in")

    def test_uses_entries_must_match_crates(self):
        for text, reason in (
            ("## Crates\n", "exactly one .*thin-rust-a"),
            (self.uses.read_text() + "\n### `thin-rust-b`\n", "unknown crate: thin-rust-b"),
        ):
            with self.subTest(text=text):
                self.uses.write_text(text)
                self.refused(reason)


class LicensePolicy(unittest.TestCase):
    def test_only_a_named_crate_states_the_terms_of_unicode_tables(self):
        inherited = {"workspace": True}
        path = Path("Cargo.toml")
        check.check_license(path, "thin-rust-a", inherited)
        check.check_license(path, "thin-rust-regex", check.TABLES)
        for name, stated, reason in (
            ("thin-rust-a", check.TABLES, "inherit package.license"),
            ("thin-rust-a", check.CODE, "inherit package.license"),
            ("thin-rust-regex", inherited, "AND Unicode-3.0"),
        ):
            with self.subTest(name=name, stated=stated):
                with self.assertRaisesRegex(SystemExit, reason):
                    check.check_license(path, name, stated)


class UnsafePolicy(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def package(self, **sources):
        targets = []
        for name, source in sources.items():
            path = self.root / f"{name}.rs"
            path.write_text(source)
            targets.append({"src_path": str(path), "kind": [name]})
        manifest = str(self.root / "Cargo.toml")
        return {"targets": targets, "dependencies": [], "manifest_path": manifest}

    def test_first_item_after_comments_must_forbid_unsafe_code(self):
        forbid = check.FORBID
        self.assertTrue(check.starts_with(f"// SPDX\n\n//! Docs.\n/* note */\n{forbid}\n", forbid))
        for source in (
            "",
            "//! Docs.\nfn main() {}\n",
            f"/* {forbid} */\nfn main() {{}}\n",
            f"// {forbid}\nfn main() {{}}\n",
            f"#![expect(unsafe_code)]\n{forbid}\n",
        ):
            with self.subTest(source=source):
                self.assertFalse(check.starts_with(source, forbid))

    def test_every_target_of_a_shipped_crate_is_checked(self):
        clean = f"{check.FORBID}\n"
        tool = self.package(lib="unsafe impl Send for A {}\n")
        check.check_unsafe({"thin-rust-alloc-probe": tool})
        check.check_unsafe({"thin-rust-a": self.package(lib=clean, build=clean)})
        for target in ("main", "build", "real"):
            with self.subTest(target=target):
                seeded = self.package(lib=clean, **{target: "fn main() { unsafe {} }\n"})
                with self.assertRaisesRegex(SystemExit, f"{target}.rs"):
                    check.check_unsafe({"thin-rust-a": seeded})

    def test_a_crate_without_a_kernel_holds_no_unsafe_code_in_any_source(self):
        crate = {"thin-rust-a": self.package(lib=f"{check.FORBID}\nmod macros;\n")}
        other = self.root / "macros.rs"
        other.write_text('// unsafe {}\nconst A: &str = "unsafe {}";\n')
        check.check_unsafe(crate)
        other.write_text("#[macro_export]\nmacro_rules! go { () => { unsafe {} } }\n")
        with self.assertRaisesRegex(SystemExit, "macros.rs: thin-rust-a has no kernel"):
            check.check_unsafe(crate)

    def test_a_nested_block_comment_fails(self):
        # Rust reads the attribute as part of the outer comment.
        hidden = f"/* /* */ {check.FORBID} */\nfn main() {{}}\n"
        plain = f"{check.FORBID}\n"
        for sources in ({"lib": hidden}, {"lib": plain, "other": f"{plain}/* a /* b */ */\n"}):
            with self.subTest(sources=sources), self.assertRaisesRegex(SystemExit, "inside another"):
                check.check_unsafe({"thin-rust-a": self.package(**sources)})
        for change in ({"safe": "/* /* */ */\n"}, {"kernel": f"/*/* */*/\n{self.KERNEL}"}):
            with self.subTest(change=change), self.assertRaisesRegex(SystemExit, "inside another"):
                self.accelerated(**change)

    LIBRARY = (
        f"{check.DENY}\nmod safe;\n"
        '#[cfg_attr(\n    not(target_family = "wasm"),\n'
        '    expect(unsafe_code, reason = "speed")\n)]\nmod kernel;\n'
    )
    KERNEL = (
        "// unsafe fn in a comment\n"
        "fn go(x: &str) {\n"
        "    // SAFETY: the caller has checked it,\n"
        "    // twice.\n"
        "    unsafe { run(\"unsafe fn\", '\"') }\n"
        "}\n"
    )

    WASM_FREE = 'not(target_family = "wasm")'
    X86_OR_ARM = 'any(target_arch = "x86_64", all(target_arch = "aarch64", target_endian = "little"))'

    def accelerated(
        self,
        lib=LIBRARY,
        kernel=KERNEL,
        safe="fn f() {}\n",
        main=check.FORBID,
        condition=WASM_FREE,
    ):
        package = self.package(lib=lib, main=main)
        (self.root / "kernel.rs").write_text(kernel)
        (self.root / "safe.rs").write_text(safe)
        with patch.dict(check.KERNELS, {"thin-rust-a": ("kernel.rs", condition)}, clear=True):
            check.check_unsafe({"thin-rust-a": package})

    def test_a_declared_kernel_may_hold_proved_unsafe_blocks(self):
        self.accelerated()

    def test_a_kernel_may_hold_functions_with_a_contract_and_proved_implementations(self):
        self.accelerated(
            kernel="/// Goes.\n///\n/// # Safety\n/// The caller has checked it.\nunsafe fn go() {}\n"
            "// SAFETY: the count is atomic.\nunsafe impl Send for A {}\n"
            "struct Table {\n    go: unsafe fn(),\n}\n"
        )
        contract = "state the contract of the unsafe function"
        for reason, kernel in (
            (contract, "unsafe fn go() {}\n"),
            (contract, "// SAFETY: the caller has checked it.\nunsafe fn go() {}\n"),
            (contract, "/// # Safety\nunsafe fn go() {}\n"),
            (contract, "/// # Safety\n///\nunsafe fn go() {}\n"),
            (contract, "/// # Safety\n/// # Panics\n/// Never.\nunsafe fn go() {}\n"),
            (contract, "/// # Safety\n/// Checked.\n\nunsafe fn go() {}\n"),
            ("in a // SAFETY: comment", "unsafe impl Send for A {}\n"),
            ("in a // SAFETY: comment", "/// # Safety\n/// Checked.\nunsafe impl Send for A {}\n"),
            ("implementations only", "// SAFETY: checked.\nunsafe trait A {}\n"),
        ):
            with self.subTest(kernel=kernel), self.assertRaisesRegex(SystemExit, reason):
                self.accelerated(kernel=kernel)

    def test_a_kernel_may_hold_a_naked_function_with_a_contract(self):
        contract = "/// Switches.\n///\n/// # Safety\n/// The caller owns the stack.\n"
        function = 'unsafe extern "C" fn switch(top: usize) {}\n'
        self.accelerated(kernel=f"#[unsafe(naked)]\n{contract}{function}")
        self.accelerated(kernel=f'{contract}{function}struct Table {{\n    go: unsafe extern "C" fn(usize),\n}}\n')
        for reason, kernel in (
            ("state the contract of the unsafe function", f"#[unsafe(naked)]\n{function}"),
            ("state the contract of the unsafe function", f"{contract}#[unsafe(naked)]\n{function}"),
            ("make a naked function an unsafe function", f'#[unsafe(naked)]\n{contract}extern "C" fn switch() {{}}\n'),
            ("implementations only", f"#[unsafe(no_mangle)]\n{contract}{function}"),
        ):
            with self.subTest(kernel=kernel), self.assertRaisesRegex(SystemExit, reason):
                self.accelerated(kernel=kernel)

    def test_a_declared_kernel_may_hold_proved_declarations_of_platform_functions(self):
        block = 'unsafe extern "C" {\n    fn getpid() -> i32;\n}\n'
        self.accelerated(kernel=f"// SAFETY: the signature is the documented one.\n{block}")
        for reason, kernel in (
            ("in a // SAFETY: comment", block),
            (
                "state the contract of the unsafe function",
                '// SAFETY: a.\nunsafe extern "C" fn f() {}\n',
            ),
            (
                "state the contract of the unsafe function",
                f"// SAFETY: a.\n{block}".replace("    fn", "    // SAFETY: b.\n    unsafe fn"),
            ),
        ):
            with self.subTest(kernel=kernel), self.assertRaisesRegex(SystemExit, reason):
                self.accelerated(kernel=kernel)
        with self.assertRaisesRegex(SystemExit, "belongs in kernel.rs"):
            self.accelerated(safe=f"// SAFETY: a.\n{block}")

    def test_unsafe_code_outside_the_rule_fails(self):
        proof = "    // SAFETY: the caller has checked it,\n    // twice.\n"
        library, kernel = self.LIBRARY, self.KERNEL
        for reason, change in (
            ("in a // SAFETY: comment", {"kernel": kernel.replace(proof, "")}),
            ("in a // SAFETY: comment", {"kernel": kernel.replace(proof, proof + "\n")}),
            ("belongs in kernel.rs", {"safe": f"fn f() {{\n{proof}    unsafe {{}}\n}}\n"}),
            ("belongs in kernel.rs", {"lib": f"{library}unsafe fn f() {{}}\n"}),
            ("lib.rs: start this", {"lib": library.replace("deny", "warn")}),
            ("main.rs: start this", {"main": check.DENY}),
            ("mod kernel alone", {"lib": library.replace("mod kernel", "mod other")}),
            ("mod kernel alone", {"lib": library.replace("expect", "allow")}),
            ("other target free", {"lib": library.replace('"wasm"', '"unix"')}),
            (
                "other target free",
                {"lib": library.replace('"wasm"', '"unix"') + '// not(target_family = "wasm")\n'},
            ),
            ("change the unsafe_code lint", {"safe": "#[expect(unsafe_code)]\nfn f() {}\n"}),
            ("change the unsafe_code lint", {"kernel": "#![allow(unsafe_code)]\n"}),
        ):
            with self.subTest(change=change), self.assertRaisesRegex(SystemExit, reason):
                self.accelerated(**change)

    def test_a_kernel_crate_pulls_in_no_unread_file(self):
        self.accelerated(safe='const A: &str = include_str!("a.txt"); // include!\n')
        for source in (
            'include!("a.txt");\n',
            "use core::include as pull;\n",
            '#[path = "a.txt"]\nmod a;\n',
            '#[cfg_attr(all(), path = "a.txt")]\nmod a;\n',
        ):
            for file in ("safe", "kernel"):
                with (
                    self.subTest(source=source, file=file),
                    self.assertRaisesRegex(SystemExit, "does not read"),
                ):
                    self.accelerated(**{file: source})

    def test_the_library_states_the_condition_of_its_kernel(self):
        formatted = (
            'any(\n        target_arch = "x86_64",\n'
            '        all(target_arch = "aarch64", target_endian = "little"),\n    )'
        )
        own = self.LIBRARY.replace(self.WASM_FREE, formatted)
        self.accelerated(lib=own, condition=self.X86_OR_ARM)
        for lib, condition in (
            (own, self.WASM_FREE),
            (self.LIBRARY, self.X86_OR_ARM),
            (own.replace("x86_64", "x86"), self.X86_OR_ARM),
            (own.replace("x86_64", "x86 _64"), self.X86_OR_ARM),
            (own.replace("any(", "any(unix, "), self.X86_OR_ARM),
            (own.replace("any(", "any(/* all */"), self.X86_OR_ARM),
        ):
            with self.subTest(lib=lib), self.assertRaisesRegex(SystemExit, "every other target free"):
                self.accelerated(lib=lib, condition=condition)

    def test_no_kernel_condition_admits_webassembly(self):
        for condition in (
            self.WASM_FREE,
            self.X86_OR_ARM,
            'all(unix, not(any(target_family = "wasm", target_os = "none")))',
        ):
            with self.subTest(condition=condition):
                self.assertTrue(check.excludes_wasm(condition))
        for condition in (
            "unix",
            "all()",
            'target_family = "wasm"',
            'target_arch = "wasm32"',
            'not(target_arch = "wasm32")',
            'not(target_family = "unix")',
            'not(all(target_family = "wasm", target_os = "none"))',
            'any(target_arch = "x86_64", target_endian = "little")',
            'not(target_arch = "x86_64")',
            r'target_arch = "\x77asm32"',
            r'target_arch = "\u{77}asm32"',
            'target_arch = r"wasm32"',
            'any(target_arch = "x86_64", target_arch = r"wasm32")',
            'target_arch = "x86_64" unix',
            'any(target_arch = "x86_64" target_arch = "x86")',
            'version(target_arch = "x86_64")',
            'any(target_arch = "x86_64"',
            "",
        ):
            kernels = {"thin-rust-a": ("kernel.rs", condition)}
            with (
                self.subTest(condition=condition),
                patch.dict(check.KERNELS, kernels, clear=True),
                self.assertRaisesRegex(SystemExit, "may include WebAssembly"),
            ):
                check.check_kernel_list({"thin-rust-a": {}})

    def test_a_safety_comment_states_a_proof(self):
        for proof in ("// SAFETY:", "// SAFETY: ", "// SAFETY:  \n// "):
            kernel = f"fn go() {{\n{proof}\nunsafe {{ run() }}\n}}\n"
            with self.subTest(proof=proof), self.assertRaisesRegex(SystemExit, "// SAFETY: comment"):
                self.accelerated(kernel=kernel)

    def test_only_a_line_feed_ends_a_line(self):
        # A separator that Rust reads as part of a comment must not shift the
        # lines and place a distant proof above the block.
        for separator in ("\u2028", "\x0c", "\x85"):
            kernel = f"// a{separator}// SAFETY: far away\nfn go() {{\n    unsafe {{ run() }}\n}}\n"
            with (
                self.subTest(separator=separator),
                self.assertRaisesRegex(SystemExit, "// SAFETY: comment"),
            ):
                self.accelerated(kernel=kernel)

    def test_a_kernel_needs_its_crate_and_its_file(self):
        with self.assertRaisesRegex(SystemExit, "unknown crate"):
            check.check_kernel_list({})
        package = self.package(lib=self.LIBRARY)
        with self.assertRaisesRegex(SystemExit, "missing kernel module"):
            check.check_unsafe({"thin-rust-hex": package})

    def test_development_tool_is_a_dev_dependency_only(self):
        def uses(tool, kind):
            dep = {"name": tool, "kind": kind}
            return {"thin-rust-a": {"dependencies": [dep]}}

        for tool in ("thin-rust-alloc-probe", "thin-rust-testkit"):
            check.check_dev_tool_edges(uses(tool, "dev"))
            for kind in (None, "build"):
                with (
                    self.subTest(tool=tool, kind=kind),
                    self.assertRaisesRegex(SystemExit, "development tool"),
                ):
                    check.check_dev_tool_edges(uses(tool, kind))

    def test_a_crate_inherits_each_entry_for_another_crate(self):
        members = {"thin-rust-a": {}, "thin-rust-b": {}}
        inherited = {"workspace": True, "features": ["std"]}
        check.check_inherited(
            "Cargo.toml",
            {
                "dependencies": {"thin-rust-b": inherited, "outside": "1.0.0"},
                "target": {"cfg(unix)": {"dev-dependencies": {"b": inherited | {"package": "thin-rust-b"}}}},
            },
            members,
        )
        own = {"version": "0.1.1", "path": "../thin-rust-b"}
        for table in check.TABLES_OF_DEPENDENCIES:
            for entry in ("0.1.1", own, own | {"package": "thin-rust-b"}):
                for data in ({table: {"thin-rust-b": entry}}, {"target": {"cfg(unix)": {table: {"thin-rust-b": entry}}}}):
                    with (
                        self.subTest(table=table, entry=entry),
                        self.assertRaisesRegex(SystemExit, f"inherit thin-rust-b in {table}"),
                    ):
                        check.check_inherited("Cargo.toml", data, members)

    def test_a_crate_takes_each_internal_requirement_from_the_workspace(self):
        def requires(requirement, declared):
            dep = {"name": "thin-rust-b", "req": requirement}
            packages = {"thin-rust-a": {"dependencies": [dep]}, "thin-rust-b": {"dependencies": []}}
            check.check_requirements(packages, declared)

        for entry in ("0.1.1", {"version": "0.1.1", "path": "crates/thin-rust-b"}):
            requires("^0.1.1", {"thin-rust-b": entry})
            for requirement in ("^0.1.0", "^0.1.2", "^0.2.0", "=0.1.1", ">=0.1.1", "^0.1", "*"):
                with (
                    self.subTest(requirement=requirement),
                    self.assertRaisesRegex(SystemExit, "inherit the requirement"),
                ):
                    requires(requirement, {"thin-rust-b": entry})
        with self.assertRaisesRegex(SystemExit, "declare thin-rust-b"):
            requires("^0.1.1", {})
        with self.assertRaisesRegex(SystemExit, "state a version for thin-rust-b"):
            requires("^0.1.1", {"thin-rust-b": {"path": "crates/thin-rust-b"}})


class OutsidePackages(unittest.TestCase):
    def edge(self, kind, **change):
        dep = {"name": "outside", "kind": kind, "source": "registry"} | change
        packages = {"thin-rust-a": {"dependencies": [dep]}, "thin-rust-b": {"dependencies": []}}
        check.check_outside_edges(packages, {Path("/crates/b")})

    def approve(self, name):
        return patch.object(check, "APPROVED", frozenset({name}))

    def test_a_member_is_no_outside_package(self):
        member = {"name": "thin-rust-b", "source": None, "path": "/crates/b"}
        for kind in (None, "build", "dev"):
            self.edge(kind, **member)
            for change in ({"path": "/other/b"}, {"path": None}, {"source": "registry"}):
                with self.subTest(kind=kind, change=change), self.assertRaises(SystemExit):
                    self.edge(kind, **member | change)

    def test_a_normal_or_build_edge_has_no_exception(self):
        for kind, word in ((None, "normal"), ("build", "build")):
            reason = f"thin-rust-a: outside package outside is a {word} dependency"
            with self.subTest(kind=kind), self.assertRaisesRegex(SystemExit, reason):
                self.edge(kind)
            with self.approve("outside"), self.assertRaisesRegex(SystemExit, reason):
                self.edge(kind)

    def test_a_development_edge_needs_approval_by_name(self):
        reason = "thin-rust-a: outside package outside is a development dependency"
        with self.assertRaisesRegex(SystemExit, reason):
            self.edge("dev")
        with self.approve("other"), self.assertRaisesRegex(SystemExit, reason):
            self.edge("dev")
        with self.approve("outside"):
            self.edge("dev")

    def test_the_lock_file_names_members_and_approved_packages_alone(self):
        members = {"thin-rust-a": {}}
        own = {"name": "thin-rust-a", "version": "0.1.0"}
        check.check_lock(members, {"version": 4, "package": [own]})
        outside = {"name": "outside", "version": "1.2.3", "source": "registry"}
        for package in (outside, own | {"source": "registry"}):
            reason = f"Cargo.lock: outside package {package['name']} {package['version']}"
            with self.subTest(package=package), self.assertRaisesRegex(SystemExit, reason):
                check.check_lock(members, {"package": [own, package]})
        with self.approve("outside"):
            check.check_lock(members, {"package": [own, outside]})

    def test_a_script_anywhere_needs_approval_for_an_outside_import(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)

            def write(file, source):
                path = folder / file
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(source)
                return path

            clean = [
                write("tools/own.py", "import json, os.path\nfrom . import own\n"),
                write("tools/run.mjs", 'import { a } from "node:fs/promises";\n'),
                write("docs/a.js", 'const a = require("node:fs"), b = require("../b.js");\n'),
                write("docs/b.js", '// import a from "outside";\nconst a = "http://a/*"; /* b */\n'),
                write("tools/build", "#!/bin/sh\nimport outside\n"),
                write("tools/words", "import outside\n"),
            ]
            check.check_imports(clean)
            for file, source in (
                ("tools/bad.py", "import own\ndef f():\n    import outside.part\n"),
                ("tools/bad.py", "from outside.part import a\n"),
                ("tools/deep/bad.py", "import outside\n"),
                ("docs/bad.py", "import outside\n"),
                ("tools/bad.mjs", 'import a from "outside";\n'),
                ("tools/bad.mjs", 'const a = await import("outside");\n'),
                ("crates/a/bad.js", "const a = require('outside');\n"),
                ("bad.cjs", "const a = require(`outside`);\n"),
                ("bad.js", 'const a = require(/* a */ "outside");\n'),
                ("bad.mjs", 'import a from /* a */ "outside";\n'),
                ("bad.mjs", 'import a from // a\n  "outside";\n'),
                ("bad.mjs", 'const u = "http://a/*"; import a from "outside"; /* b */\n'),
                ("tools/gen", "#!/usr/bin/env python3\nimport outside\n"),
                ("tools/serve", '#!/usr/bin/env node\nrequire("outside");\n'),
                ("tools/bad.pyw", "import outside\n"),
                ("docs/bad.ts", 'import type { A } from "outside";\n'),
                ("docs/bad.mts", 'import a = require("outside");\n'),
            ):
                bad = [*clean, write(file, source)]
                reason = f"{file}: outside package outside is a tool dependency"
                with self.subTest(file=file, source=source):
                    with self.assertRaisesRegex(SystemExit, reason):
                        check.check_imports(bad)
                    with self.approve("outside"):
                        check.check_imports(bad)
            # A script imports the files beside it alone.
            with self.assertRaisesRegex(SystemExit, "outside package own"):
                check.check_imports([*clean, write("docs/other.py", "import own\n")])

    def test_a_manifest_belongs_in_the_root_or_in_a_crate(self):
        check.check_manifests(
            [Path("Cargo.toml"), Path("crates/a/Cargo.toml"), Path("crates/a/fuzz/Cargo.toml")]
        )
        for stray in ("tools/Cargo.toml", "crates/Cargo.toml", "crates/a/bench/Cargo.toml"):
            with self.subTest(stray=stray), self.assertRaisesRegex(SystemExit, f"^{stray}: "):
                check.check_manifests([Path(stray)])

    def test_a_source_file_stays_under_the_line_limit(self):
        with tempfile.TemporaryDirectory() as directory:
            under, over, text = (Path(directory, name) for name in ("a.rs", "b.rs", "c.txt"))
            under.write_text("//\n" * (check.SOURCE_LINES - 1))
            for path in (over, text):
                path.write_text("//\n" * check.SOURCE_LINES)
            check.check_source_lines([under, text])
            with self.assertRaisesRegex(SystemExit, "b.rs: 5000 lines"):
                check.check_source_lines([under, over])


LOCK = """\
[[package]]
name = "libfuzzer-sys"
version = "0.4.13"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "thin-rust-a"
version = "0.1.0"

[[package]]
name = "thin-rust-a-fuzz"
version = "0.0.0"
dependencies = [
 "libfuzzer-sys",
 "thin-rust-a",
]
"""


class FuzzCrates(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        fuzz = self.root / "crates/thin-rust-a/fuzz"
        fuzz.mkdir(parents=True)
        self.manifest = fuzz / "Cargo.toml"
        self.lock = fuzz / "Cargo.lock"
        self.manifest.write_text(
            '[package]\nname = "thin-rust-a-fuzz"\nversion = "0.0.0"\npublish = false\n\n'
            '[dependencies]\nlibfuzzer-sys = "0.4"\nthin-rust-a = { path = ".." }\n\n'
            "[workspace]\n"
        )
        self.lock.write_text(LOCK)
        (self.root / "crates/thin-rust-a/Cargo.toml").write_text("[package]\nname = \"thin-rust-a\"\n")

    def run_check(self):
        with contextlib.chdir(self.root):
            check.check_fuzz_crates([Path("crates/thin-rust-a/fuzz/Cargo.toml")])

    def test_an_approved_fuzz_crate_passes(self):
        self.run_check()

    def test_a_fuzz_crate_is_unpublished_and_joins_no_workspace(self):
        for text, reason in (
            (self.manifest.read_text().replace("publish = false\n", ""), "publish = false"),
            (self.manifest.read_text().replace("\n[workspace]\n", "\n"), "own workspace"),
        ):
            with self.subTest(reason=reason):
                self.manifest.write_text(text)
                with self.assertRaisesRegex(SystemExit, reason):
                    self.run_check()

    def test_an_outside_package_is_named_by_fuzz_approved_alone(self):
        text = self.manifest.read_text()
        self.manifest.write_text(text.replace('libfuzzer-sys = "0.4"\n', 'libfuzzer-sys = "0.4"\nserde = "1"\n'))
        with self.assertRaisesRegex(SystemExit, "serde is an outside package"):
            self.run_check()
        self.manifest.write_text(text)
        self.lock.write_text(LOCK + '\n[[package]]\nname = "serde"\nversion = "1.0.0"\n'
                             'source = "registry+https://github.com/rust-lang/crates.io-index"\n')
        with self.assertRaisesRegex(SystemExit, "outside package serde 1.0.0"):
            self.run_check()

    def test_an_approved_name_from_another_place_is_refused(self):
        text = self.manifest.read_text()
        for dependency, reason in (
            ('libc = { path = "../../../../outside/libc" }\n', "path dependency outside"),
            ('libc = { git = "https://example.invalid/libc" }\n', "git or alternative"),
        ):
            with self.subTest(reason=reason):
                self.manifest.write_text(
                    text.replace('libfuzzer-sys = "0.4"\n', 'libfuzzer-sys = "0.4"\n' + dependency)
                )
                with self.assertRaisesRegex(SystemExit, reason):
                    self.run_check()
        self.manifest.write_text(text)
        self.lock.write_text(
            LOCK + '\n[[package]]\nname = "libc"\nversion = "0.2.192"\n'
            'source = "registry+https://example.invalid/index"\n'
        )
        with self.assertRaisesRegex(SystemExit, "from a source other than crates.io"):
            self.run_check()

    def test_a_fuzz_crate_commits_its_lock_file(self):
        self.lock.unlink()
        with self.assertRaisesRegex(SystemExit, "commits its Cargo.lock"):
            self.run_check()

    def test_a_target_table_and_an_alias_name_their_package(self):
        text = self.manifest.read_text()
        self.manifest.write_text(
            text + '\n[target."cfg(unix)".dependencies]\nserde = "1"\n'
        )
        with self.assertRaisesRegex(SystemExit, "serde is an outside package"):
            self.run_check()
        self.manifest.write_text(
            text.replace('libfuzzer-sys = "0.4"\n', 'cc = { package = "serde", version = "1" }\n')
        )
        with self.assertRaisesRegex(SystemExit, "serde is an outside package"):
            self.run_check()

    def test_a_lock_file_that_does_not_list_the_manifest_is_refused(self):
        self.manifest.write_text(self.manifest.read_text().replace(
            'libfuzzer-sys = "0.4"\n', 'libfuzzer-sys = "0.4"\nthin-rust-b = { path = "../../thin-rust-b" }\n'
        ))
        with self.assertRaisesRegex(SystemExit, "does not resolve"):
            self.run_check()

    def test_a_patch_table_is_refused(self):
        self.manifest.write_text(self.manifest.read_text() + '\n[patch.crates-io]\nserde = { path = "/opt/serde" }\n')
        with self.assertRaisesRegex(SystemExit, "no \\[patch\\] or \\[replace\\] table"):
            self.run_check()

    def test_only_a_crate_fuzz_folder_is_a_fuzz_manifest(self):
        for path, fuzz in (
            ("crates/a/fuzz/Cargo.toml", True),
            ("crates/a/fuzz/nested/Cargo.toml", False),
            ("crates/a/bench/Cargo.toml", False),
            ("Cargo.toml", False),
        ):
            with self.subTest(path=path):
                self.assertEqual(check.is_fuzz_manifest(Path(path)), fuzz)


if __name__ == "__main__":
    unittest.main()
