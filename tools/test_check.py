# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the crate guide check on a small checkout."""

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

    LIBRARY = (
        f"{check.DENY}\nmod safe;\n"
        '#[expect(\n    unsafe_code,\n    reason = "speed"\n)]\nmod kernel;\n'
    )
    KERNEL = (
        "// unsafe fn in a comment\n"
        "fn go(x: &str) {\n"
        "    // SAFETY: the caller has checked it,\n"
        "    // twice.\n"
        "    unsafe { run(\"unsafe fn\", '\"') }\n"
        "}\n"
    )

    def accelerated(self, lib=LIBRARY, kernel=KERNEL, safe="fn f() {}\n", main=check.FORBID):
        package = self.package(lib=lib, main=main)
        (self.root / "kernel.rs").write_text(kernel)
        (self.root / "safe.rs").write_text(safe)
        with patch.dict(check.KERNELS, {"thin-rust-a": "kernel.rs"}, clear=True):
            check.check_unsafe({"thin-rust-a": package})

    def test_a_declared_kernel_may_hold_proved_unsafe_blocks(self):
        self.accelerated()

    def test_unsafe_code_outside_the_rule_fails(self):
        proof = "    // SAFETY: the caller has checked it,\n    // twice.\n"
        library, kernel = self.LIBRARY, self.KERNEL
        for reason, change in (
            ("in a // SAFETY: comment", {"kernel": kernel.replace(proof, "")}),
            ("in a // SAFETY: comment", {"kernel": kernel.replace(proof, proof + "\n")}),
            ("unsafe blocks only", {"kernel": f"{proof}unsafe fn f() {{}}\n"}),
            ("unsafe blocks only", {"kernel": f"{proof}unsafe impl Send for A {{}}\n"}),
            ("belongs in kernel.rs", {"safe": f"fn f() {{\n{proof}    unsafe {{}}\n}}\n"}),
            ("belongs in kernel.rs", {"lib": f"{library}unsafe fn f() {{}}\n"}),
            ("lib.rs: start this", {"lib": library.replace("deny", "warn")}),
            ("main.rs: start this", {"main": check.DENY}),
            ("mod kernel alone", {"lib": library.replace("mod kernel", "mod other")}),
            ("mod kernel alone", {"lib": library.replace("expect", "allow")}),
            ("change the unsafe_code lint", {"safe": "#[expect(unsafe_code)]\nfn f() {}\n"}),
            ("change the unsafe_code lint", {"kernel": "#![allow(unsafe_code)]\n"}),
        ):
            with self.subTest(change=change), self.assertRaisesRegex(SystemExit, reason):
                self.accelerated(**change)

    def test_a_kernel_needs_its_crate_and_its_file(self):
        with self.assertRaisesRegex(SystemExit, "unknown crate"):
            check.check_kernel_list({})
        package = self.package(lib=self.LIBRARY)
        with self.assertRaisesRegex(SystemExit, "missing kernel module"):
            check.check_unsafe({"thin-rust-hex": package})

    def test_development_tool_is_a_dev_dependency_only(self):
        def uses(kind):
            dep = {"name": "thin-rust-alloc-probe", "kind": kind}
            return {"thin-rust-a": {"dependencies": [dep]}}

        check.check_dev_tool_edges(uses("dev"))
        for kind in (None, "build"):
            with self.subTest(kind=kind), self.assertRaisesRegex(SystemExit, "development tool"):
                check.check_dev_tool_edges(uses(kind))


if __name__ == "__main__":
    unittest.main()
