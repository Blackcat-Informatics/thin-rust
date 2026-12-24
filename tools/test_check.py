# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the crate guide check on a small checkout."""

import tempfile
import unittest
from pathlib import Path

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
            targets.append({"src_path": str(path)})
        return {"targets": targets, "dependencies": []}

    def test_first_item_after_comments_must_forbid_unsafe_code(self):
        forbid = check.FORBID
        self.assertTrue(check.forbids_unsafe(f"// SPDX\n\n//! Docs.\n/* note */\n{forbid}\n"))
        for source in (
            "",
            "//! Docs.\nfn main() {}\n",
            f"/* {forbid} */\nfn main() {{}}\n",
            f"// {forbid}\nfn main() {{}}\n",
            f"#![expect(unsafe_code)]\n{forbid}\n",
        ):
            with self.subTest(source=source):
                self.assertFalse(check.forbids_unsafe(source))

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
