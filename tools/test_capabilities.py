# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check the registry selection and offline guide against small fixtures."""

import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import capabilities as guide


class Capabilities(unittest.TestCase):
    def test_archive_selection(self):
        name = "thin-rust-test"
        digest = hashlib.sha256(b"test").hexdigest()
        versions = {
            v: {"name": name, "cksum": digest, "yanked": v == "1.0.0"}
            for v in ("0.0.0", "0.1.9", "0.1.10", "1.0.0", "2.0.0-rc.1")
        }
        record = guide.latest(name, versions, lambda url: b"test")
        self.assertEqual(record, {"version": "0.1.10", "bytes": 4, "sha256": digest})
        with self.assertRaisesRegex(SystemExit, "archive mismatch"):
            guide.latest(name, versions, lambda url: b"other")
        self.assertIsNone(guide.latest(name, {"0.0.0": versions["0.0.0"]}, self.fail))

    def test_offline_drift(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            name = "thin-rust-test"
            (folder / "measurements.md").touch()
            (folder / "README.md").touch()
            (folder / "examples").mkdir()
            (folder / "examples" / f"{name}-portable.rs").touch()
            costs = folder / "OPTIMIZATIONS.md"
            costs.write_text("## Resources\nTwo buffers.\n")
            package = {
                "manifest_path": folder / "Cargo.toml", "version": "0.1.1",
                "features": {"default": ["std"], "std": []},
                "dependencies": [{"name": "thin-rust-helper", "kind": "dev"}],
            }
            packages = {name: package}
            snapshot = {name: None}
            with patch.object(guide, "INDEX", folder / "index.md"), patch.object(
                guide, "SNAPSHOT", folder / "registry.json"
            ):
                guide.SNAPSHOT.write_text(json.dumps(snapshot))
                text = guide.render(packages, {}, snapshot)
                self.assertNotIn("helper", text)
                guide.INDEX.write_text(text)
                guide.check(packages, {})
                package["version"] = "0.1.2"
                with self.assertRaisesRegex(SystemExit, "regenerate"):
                    guide.check(packages, {})
                snapshot[name] = {"bytes": 1, "version": "0.1.0", "sha256": 10**63}
                with self.assertRaisesRegex(SystemExit, "invalid archive"):
                    guide.render(packages, {}, snapshot)
                costs.write_text("## Resources\n")
                with self.assertRaisesRegex(SystemExit, "Resources"):
                    guide.check(packages, {})
