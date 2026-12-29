# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise Census version, dependency evidence and retirement checks."""

import subprocess
import tempfile
import unittest
from contextlib import chdir
from pathlib import Path
from unittest.mock import patch

import census


class PinnedRelease(unittest.TestCase):
    def test_only_the_pinned_release_is_accepted(self):
        census.require_version(f"{census.CENSUS} {census.VERSION}\n")
        for reported in (
            None,
            "",
            f"{census.CENSUS} 0.10.1",
            f"{census.CENSUS} {census.VERSION}0",
        ):
            with self.subTest(reported=reported), self.assertRaises(SystemExit):
                census.require_version(reported)


class DependencySnapshot(unittest.TestCase):
    def test_failed_refresh_preserves_the_previous_snapshot(self):
        with tempfile.TemporaryDirectory() as root, chdir(root):
            snapshot = Path("raf-deps-snapshot.ttl")
            snapshot.write_bytes(b"reviewed")
            with (
                patch("census.subprocess.check_output", return_value="input-id"),
                patch("census.subprocess.run") as run,
            ):
                run.return_value = subprocess.CompletedProcess(["cargo"], 1)
                with self.assertRaises(SystemExit):
                    census.refresh_dependencies()
                self.assertEqual(snapshot.read_bytes(), b"reviewed")

                run.side_effect = [
                    subprocess.CompletedProcess(["cargo"], 0),
                    subprocess.CalledProcessError(1, ["census", "deps", "snapshot"]),
                ]
                with self.assertRaises(subprocess.CalledProcessError):
                    census.refresh_dependencies()
                self.assertEqual(snapshot.read_bytes(), b"reviewed")


class DonorRetirement(unittest.TestCase):
    def test_a_retired_crate_body_in_the_donor_is_reported(self):
        root = "https://example.invalid/report"
        kept = f"{root}#unit/thin_rust_kept::read@crates/thin-rust-kept/src/lib.rs:1:0"
        gone = f"{root}#unit/thin_rust_gone::read@crates/thin-rust-gone/src/lib.rs:9:80"
        header = (
            f"<{root}> <{census.RDF_TYPE}> <{census.REPORT}ReferenceMatches> .\n"
            f'<{root}> <{census.REPORT}reportForm> "{census.FORM}"^^<{census.INTEGER}> .\n'
        )
        body = "".join(
            f"<{root}> <{census.REPORT}witness> <{root}#w{index}> .\n"
            f"<{root}#w{index}> <{census.REPORT}consumer> <{unit}> .\n"
            f'<{unit}> <{census.REPORT}package> "{package}" .\n'
            for index, (unit, package) in enumerate(
                ((kept, "thin-rust-kept"), (gone, "thin-rust-gone"))
            )
        )
        self.assertEqual(
            census.retired_copies(header + body, {"thin-rust-gone"}),
            ["thin_rust_gone::read@crates/thin-rust-gone/src/lib.rs:9:80"],
        )
        self.assertEqual(census.retired_copies(header + body, {"thin-rust-other"}), [])
        self.assertEqual(census.retired_copies(header, {"thin-rust-gone"}), [])
        for report in (
            "",
            body,
            header.replace(f'"{census.FORM}"', '"7"') + body,
            header + f"<{root}#w> <{census.REPORT}consumer> <{kept}> .\n",
            header + f"<{root}#w> <{census.REPORT}consumer> _:unit .\n",
            header + body.replace("#consumer>", "#user>"),
            header + f"<{kept}> <{census.REPORT}package> <{root}#package> .\n",
            (header + body).replace("report/1#", "report/2#"),
        ):
            with self.subTest(report=report), self.assertRaises(SystemExit):
                census.retired_copies(report, {"thin-rust-gone"})

    def test_a_donor_needs_a_full_revision_and_its_crates(self):
        revision = "0123456789abcdef0123456789abcdef01234567"
        donors = census.read_donors(
            f'[donor]\nrevision = "{revision}"\ncrates = ["thin-rust-gone"]\n'
        )
        self.assertEqual(donors["donor"]["crates"], ["thin-rust-gone"])
        self.assertEqual(census.read_donors(""), {})
        for text in (
            '[donor]\nrevision = "0123456"\ncrates = ["thin-rust-gone"]\n',
            f'[donor]\nrevision = "{revision}"\ncrates = []\n',
            f'[donor]\nrevision = "{revision}"\n',
            f'[donor]\nrevision = "{revision}"\ncrates = ["a"]\nextra = 1\n',
        ):
            with self.subTest(text=text), self.assertRaises(SystemExit):
                census.read_donors(text)


if __name__ == "__main__":
    unittest.main()
