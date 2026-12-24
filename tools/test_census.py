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


if __name__ == "__main__":
    unittest.main()
