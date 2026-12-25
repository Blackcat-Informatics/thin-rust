# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the publication boundary with original, in-memory package data."""

import hashlib
import io
import json
import os
import tarfile
import tempfile
import unittest
import urllib.error
from pathlib import Path
from unittest.mock import patch

from check import staged_sources
from provenance import CODE, TEXTS, inventory
from release import fetch, identity, pending, verify_archive, verify_served


class ReleaseChecks(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.name = "thin-rust-sample"
        self.pkg = {"name": self.name, "version": "1.0.0"}
        self.packages = {self.name: self.pkg}
        self.archive = Path(directory.name) / f"{self.name}-1.0.0.crate"
        self.record = Path(directory.name) / "sample.json"
        header = f"SPDX-License-Identifier: {CODE}\n"
        package = f'name = "{self.name}"\nversion = "1.0.0"\n'
        self.files = {
            "Cargo.toml.orig": f"# {header}[package]\n{package}license.workspace = true\n".encode(),
            "src/lib.rs": f"// {header}".encode(),
            "README.md": b"<!-- SPDX-License-Identifier: CC-BY-4.0 -->\n",
        }
        self.review = {
            "crate": self.name,
            "version": "1.0.0",
            "license": CODE,
            "origin": "Independently authored test case",
            "review": "Test fixture",
            "generated": {},
            "dependencies": {},
            "files": {k: hashlib.sha256(v).hexdigest() for k, v in self.files.items()},
        }
        self.files.update({p: Path(p).read_bytes() for p in TEXTS})
        self.files["Cargo.toml"] = (
            f'[package]\n{package}license = "{CODE}"\nrust-version = "1.98"\n'
        ).encode()
        self.files["Cargo.lock"] = f"version = 4\n[[package]]\n{package}".encode()

    def verify(self):
        self.record.write_text(json.dumps(self.review))
        files, dependencies = inventory(self.record, self.pkg)
        with tarfile.open(self.archive, "w:gz") as tar:
            for path, payload in self.files.items():
                info = tarfile.TarInfo(f"{self.archive.stem}/{path}")
                info.size = len(payload)
                tar.addfile(info, io.BytesIO(payload))
        verify_archive(self.archive, self.packages, self.name, files, dependencies)

    def test_reviewed_library(self):
        self.verify()

    def test_checkout_requires_review_of_unshipped_tests(self):
        snapshot = self.record.parent
        root = snapshot / "crates/sample"
        for name, content in self.files.items():
            if name in ("Cargo.lock", "Cargo.toml"):
                continue
            path = root / ("Cargo.toml" if name == "Cargo.toml.orig" else name)
            path.parent.mkdir(exist_ok=True, parents=True)
            path.write_bytes(content)
        test = root / "tests/boundary.rs"
        test.parent.mkdir()
        test.write_bytes(self.files["src/lib.rs"])
        record = snapshot / "provenance" / f"{self.name}.json"
        record.parent.mkdir()
        with self.assertRaisesRegex(SystemExit, "missing reviewed provenance"):
            staged_sources(snapshot)
        self.review["unshipped"] = {
            "tests/boundary.rs": hashlib.sha256(test.read_bytes()).hexdigest()
        }
        record.write_text(json.dumps(self.review))
        staged_sources(snapshot)
        test.write_bytes(b"// changed case")
        with self.assertRaisesRegex(SystemExit, "tests/boundary.rs"):
            staged_sources(snapshot)

    def test_publication_requires_the_selected_crate_tag(self):
        with (
            patch.dict(os.environ, GITHUB_REF="refs/tags/thin-rust-other-v1.0.0"),
            self.assertRaisesRegex(SystemExit, "publication requires"),
        ):
            identity(self.packages, self.name, True)

    def registry(self, *entries):
        """Answer as the crates.io index does, one version on each line."""
        lines = [json.dumps({"yanked": False} | entry) for entry in entries]

        def get(url):
            self.assertEqual(url, "https://index.crates.io/th/in/thin-rust-sample")
            return "\n".join(lines).encode()

        return get

    def test_a_repeated_release_passes_over_the_accepted_archive_only(self):
        self.archive.write_bytes(b"built")
        built = {"vers": "1.0.0", "cksum": hashlib.sha256(b"built").hexdigest()}
        earlier = {"vers": "0.9.0", "cksum": "0" * 64}

        def lacks(*entries):
            return pending(self.name, "1.0.0", self.archive, self.registry(*entries))

        self.assertTrue(lacks())
        self.assertTrue(lacks(earlier))
        self.assertFalse(lacks(earlier, built))
        with self.assertRaisesRegex(SystemExit, "serves another archive"):
            lacks(built | {"cksum": "0" * 64})
        with self.assertRaisesRegex(SystemExit, "yanked"):
            lacks(built | {"yanked": True})

    def test_an_upload_is_verified_once_the_registry_serves_it(self):
        self.archive.write_bytes(b"built")
        built = {"vers": "1.0.0", "cksum": hashlib.sha256(b"built").hexdigest()}
        answers = iter([self.registry(), self.registry(built)])

        def later(url):
            return next(answers)(url)

        verify_served(self.name, "1.0.0", self.archive, later, attempts=2, pause=0)
        with self.assertRaisesRegex(SystemExit, "still lacks"):
            verify_served(
                self.name, "1.0.0", self.archive, self.registry(), attempts=2, pause=0
            )
        other = self.registry(built | {"cksum": "0" * 64})
        with self.assertRaisesRegex(SystemExit, "serves another archive"):
            verify_served(self.name, "1.0.0", self.archive, other, pause=0)

    def test_only_an_unknown_crate_reads_as_absent(self):
        def answer(code):
            error = urllib.error.HTTPError("url", code, "", {}, None)
            return patch("urllib.request.urlopen", side_effect=error)

        with answer(404):
            self.assertEqual(fetch("https://index.crates.io/th/in/x"), b"")
        with answer(503), self.assertRaisesRegex(SystemExit, "returned 503"):
            fetch("https://index.crates.io/th/in/x")

    def test_missing_origin(self):
        del self.review["origin"]
        with self.assertRaisesRegex(SystemExit, "missing origin"):
            self.verify()

    def test_generated_file_without_input_record(self):
        self.review["generated"]["src/lib.rs"] = ""
        with self.assertRaisesRegex(SystemExit, "reviewed input"):
            self.verify()

    def test_review_does_not_override_a_single_license(self):
        data = b"// SPDX-License-Identifier: MIT\n"
        self.files["src/lib.rs"] = data
        self.review["files"]["src/lib.rs"] = hashlib.sha256(data).hexdigest()
        with self.assertRaisesRegex(SystemExit, "SPDX header"):
            self.verify()

    def test_missing_license_text(self):
        del self.files["LICENSE-MULAN"]
        with self.assertRaisesRegex(SystemExit, "LICENSE-MULAN"):
            self.verify()

    def test_unreviewed_source_change(self):
        self.files["src/lib.rs"] += b"// new behavior\n"
        with self.assertRaisesRegex(SystemExit, "unreviewed contents"):
            self.verify()

    def test_unlisted_data(self):
        self.files["tables.bin"] = b"data"
        with self.assertRaisesRegex(SystemExit, "tables.bin"):
            self.verify()

    def test_registry_package_with_unreviewed_bytes(self):
        self.packages["thin-rust-other"] = {"version": "1.0.0"}
        self.review["dependencies"]["thin-rust-other"] = "0" * 64
        self.files["Cargo.lock"] += (
            '[[package]]\nname = "thin-rust-other"\nversion = "1.0.0"\n'
            'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
            f'checksum = "{"1" * 64}"\n'
        ).encode()
        with self.assertRaisesRegex(SystemExit, "packaged checksum"):
            self.verify()

    def test_external_build_dependency_on_another_target(self):
        self.files["Cargo.toml"] += (
            b'[target."cfg(windows)".build-dependencies]\nextra = {version="1"}\n'
        )
        with self.assertRaisesRegex(SystemExit, "unexpected packaged dependency"):
            self.verify()
