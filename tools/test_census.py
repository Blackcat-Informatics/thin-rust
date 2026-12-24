# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the Census release pin."""

import unittest

import census


class PinnedRelease(unittest.TestCase):
    def test_only_the_pinned_release_is_accepted(self):
        census.require_version(f"{census.CENSUS} {census.VERSION}\n")
        for reported in (
            None,
            "",
            f"{census.CENSUS} 0.10.2",
            f"{census.CENSUS} {census.VERSION}0",
        ):
            with self.subTest(reported=reported), self.assertRaises(SystemExit):
                census.require_version(reported)


class DonorRetirement(unittest.TestCase):
    def test_a_retired_crate_body_in_the_donor_is_reported(self):
        prefix = "https://example.invalid/report#unit/"
        kept = f"{prefix}thin_rust_kept::read@crates/thin-rust-kept/src/lib.rs:1:0"
        gone = f"{prefix}thin_rust_gone::read@crates/thin-rust-gone/src/lib.rs:9:80"
        report = "".join(
            f"<w{index}> <{census.REPORT}consumer> <{unit}> .\n"
            f'<{unit}> <{census.REPORT}package> "{package}" .\n'
            for index, (unit, package) in enumerate(
                ((kept, "thin-rust-kept"), (gone, "thin-rust-gone"))
            )
        )
        self.assertEqual(
            census.retired_copies(report, {"thin-rust-gone"}),
            ["thin_rust_gone::read@crates/thin-rust-gone/src/lib.rs:9:80"],
        )
        self.assertEqual(census.retired_copies(report, {"thin-rust-other"}), [])
        with self.assertRaises(SystemExit):
            census.retired_copies(f"<w> <{census.REPORT}consumer> <{kept}> .\n", set())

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
