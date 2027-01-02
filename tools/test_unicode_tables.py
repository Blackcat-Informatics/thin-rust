# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Reproduce the tracked Unicode tables and refuse changed data or tables."""

import json
import tempfile
import unittest
from pathlib import Path

import unicode_tables
from provenance import UNICODE_TABLES
from unicode_tables import CRATE, FOLDER, INVENTORY, Data


class TrackedTables(unittest.TestCase):
    def test_the_tables_are_the_output_and_an_edited_one_fails(self):
        rendered = unicode_tables.render(Path.cwd())
        unicode_tables.compare(Path.cwd(), rendered)
        path = CRATE / "unicode/tables/spans_00.rs"
        with self.assertRaisesRegex(SystemExit, "tables/spans_00.rs: differs from its data"):
            unicode_tables.compare(Path.cwd(), {path: rendered[path].replace("0x7A", "0x7B", 1)})
        with self.assertRaisesRegex(SystemExit, "spans_99.rs: no table of this tool"):
            stray = Path(CRATE, "unicode/tables/spans_99.rs")
            unicode_tables.compare(Path.cwd(), rendered, tracked=[*rendered, stray])

    def test_a_table_file_stays_under_the_line_limit(self):
        unicode_tables.bounded("a.rs", "\n" * (unicode_tables.LIMIT - 1))
        with self.assertRaisesRegex(SystemExit, "a.rs: 5000 lines; divide it"):
            unicode_tables.bounded("a.rs", "\n" * unicode_tables.LIMIT)

    def test_the_inventory_names_each_table_file(self):
        written = {
            path.relative_to(CRATE.parent).as_posix()
            for path in unicode_tables.render(Path.cwd())
            if path.is_relative_to(CRATE)
        }
        self.assertEqual(written, set(UNICODE_TABLES["thin-rust-regex"]))


class DataFiles(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        for folder in (FOLDER, "provenance"):
            (self.root / folder).mkdir(parents=True)
        name = f"{FOLDER}/PropList.txt"
        (self.root / name).write_text("0041..005A ; A # letters\n")
        digest = "9d3bb0ff7e1ec5f5e9ba4e6b4a03cc2ea5dbb2a5bfb9a1d5f4b4b4bd8a4e5a11"
        (self.root / INVENTORY).write_text(json.dumps({"data": {name: digest}}))

    def test_a_changed_or_unrecorded_file_is_refused(self):
        data = Data(self.root)
        with self.assertRaisesRegex(SystemExit, "PropList.txt: differs from the digest"):
            data.text("PropList.txt")
        with self.assertRaisesRegex(SystemExit, "names no .*Scripts.txt"):
            data.text("Scripts.txt")


class Derivations(unittest.TestCase):
    def test_categories_expand_ranges_and_exclude_surrogates(self):
        line = "{};{};{};0;L;;;;;N;;;;;\n"
        text = "".join(
            line.format(*row)
            for row in (
                ("0041", "A", "Lu"),
                ("0061", "a", "Ll"),
                ("3400", "<Han, First>", "Lo"),
                ("4DBF", "<Han, Last>", "Lo"),
                ("D800", "<Surrogate, First>", "Cs"),
                ("DFFF", "<Surrogate, Last>", "Cs"),
            )
        )
        found = unicode_tables.categories(text)
        self.assertEqual(found["L"], [(0x41, 0x41), (0x61, 0x61), (0x3400, 0x4DBF)])
        self.assertEqual(found["Cn"][-2:], [(0x4DC0, 0xD7FF), (0xE000, 0x10FFFF)])
        self.assertEqual(found["C"], found["Cn"])
        self.assertNotIn("Cs", found)
        with self.assertRaisesRegex(SystemExit, "open"):
            unicode_tables.categories(line.format("3400", "<Han, First>", "Lo"))

    def test_a_fold_class_holds_every_spelling(self):
        head = "# CaseFolding-16.0.0.txt\n"
        text = f"{head}004B; C; 006B;\n212A; C; 006B;\n00DF; F; 0073 0073;\n"
        same = [0x4B, 0x6B, 0x212A]
        self.assertEqual(unicode_tables.case_variants(text), dict.fromkeys(same, same))
        with self.assertRaisesRegex(SystemExit, "expected release"):
            unicode_tables.case_variants(text.replace("16.0.0", "17.0.0"))

    def test_a_full_fold_takes_common_and_full_rows_outside_ascii(self):
        head = "# CaseFolding-16.0.0.txt\n"
        text = f"{head}0041; C; 0061;\n1E9E; F; 0073 0073;\n1E9E; S; 00DF;\n0130; T; 0069;\n"
        self.assertEqual(unicode_tables.full_folds(text), {0x1E9E: [0x73, 0x73, 0]})
        with self.assertRaisesRegex(SystemExit, "folds twice"):
            unicode_tables.full_folds(f"{head}00C0; C; 00E0;\n00E0; C; 0061;\n")

    def test_one_alias_has_one_meaning(self):
        table = {"sc=latn": "Script=Latin"}
        unicode_tables.name_alias(table, "sc=latn", "Script=Latin")
        with self.assertRaisesRegex(SystemExit, "names both"):
            unicode_tables.name_alias(table, "sc=latn", "Script=Greek")


if __name__ == "__main__":
    unittest.main()
