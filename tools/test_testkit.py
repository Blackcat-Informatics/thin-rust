# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the judgment of a WebAssembly test run on made output."""

import os
import re
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch

import testkit

CRATE = Path(__file__).parents[1] / "crates" / testkit.CRATE
TALLY = "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;"


class Judgment(unittest.TestCase):
    def test_a_run_is_held_to_its_status_and_its_text(self):
        testkit.check_run("a", 101, "one two", 101, ["one", "two"], ["three"])
        for status, output, reason in (
            (0, "one two", "exit status 0"),
            (101, "one", "lacks 'two'"),
            (101, "one two three", "has 'three'"),
        ):
            with self.subTest(output=output), self.assertRaisesRegex(SystemExit, reason):
                testkit.check_run("a", status, output, 101, ["one", "two"], ["three"])

    def test_a_suite_passes_with_one_tally_of_passed_cases(self):
        self.assertEqual(testkit.check_suite("a", 0, f"\n{TALLY}\n"), 3)
        for status, output in (
            (101, TALLY),
            (0, ""),
            (0, TALLY.replace("3 passed", "0 passed")),
            (0, TALLY.replace("0 ignored", "1 ignored")),
            (0, f"{TALLY}\n{TALLY}"),
        ):
            with self.subTest(status=status, output=output), self.assertRaises(SystemExit):
                testkit.check_suite("a", status, output)

    def test_a_run_does_not_inherit_what_changes_a_suite(self):
        given = {"THIN_RUST_PROP_SEED": "1", "RUST_TEST_THREADS": "2", "PATH": "/bin"}
        with patch.dict(os.environ, given, clear=True):
            self.assertEqual(testkit.clean(), {"PATH": "/bin"})


class Suites(unittest.TestCase):
    def test_every_target_without_libtest_runs_on_webassembly(self):
        manifest = tomllib.loads((CRATE / "Cargo.toml").read_text(encoding="utf-8"))
        own = [test["name"] for test in manifest["test"] if test["harness"] is False]
        self.assertEqual(sorted(testkit.SUITES), sorted(own))

    def test_the_host_supplies_what_the_crate_imports(self):
        rust = (CRATE / "src/host.rs").read_text(encoding="utf-8")
        host = testkit.HOST_SCRIPT.read_text(encoding="utf-8")
        names = re.findall(r'#\[link_name = "(\w+)"\]', rust)
        self.assertGreater(len(names), 10)
        for name in names:
            with self.subTest(name=name):
                self.assertRegex(host, rf"\n      {name}(?::|,)")


if __name__ == "__main__":
    unittest.main()
