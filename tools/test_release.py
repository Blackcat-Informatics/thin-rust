# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the publication boundary with original, in-memory package data."""

import contextlib
import hashlib
import http.client
import io
import json
import os
import tarfile
import tempfile
import unittest
import urllib.error
from datetime import UTC, datetime, timedelta
from pathlib import Path
from unittest.mock import patch

from check import staged_sources
from provenance import (
    CODE,
    TABLES,
    TEXTS,
    inventory,
    locked_names,
    verify_data,
    verify_dependencies,
)
from release import (
    cutoff,
    fetch,
    identity,
    main,
    pending,
    publish_age,
    published,
    verify_archive,
    verify_rehearsed,
    verify_served,
)

ERROR = "7799c10efcbe003c7270d5bafcec00140090c136519ce1c25c8d79551200ff11"
PROBE = "86d2d6a707e02169284e4df712ce6057b0084454613b61f8707dd89af2954dfe"
# Answers of the crates.io index, one version on each line.
INDEX = {
    "https://index.crates.io/th/in/thin-rust-error": b'''\
{"name":"thin-rust-error","vers":"0.0.0","deps":[],"cksum":"f258fdad68e991e61ac4ec84741258cbf39a910f3ae39a3227135a254908d896","features":{},"yanked":true,"rust_version":"1.98","pubtime":"2026-12-25T00:00:28Z"}
{"name":"thin-rust-error","vers":"0.1.0","deps":[{"name":"thin-rust-alloc-probe","req":"^0.1.0","features":[],"optional":false,"default_features":true,"target":null,"kind":"dev"}],"cksum":"7799c10efcbe003c7270d5bafcec00140090c136519ce1c25c8d79551200ff11","features":{"default":["std"],"std":[]},"yanked":false,"rust_version":"1.98","pubtime":"2026-12-25T02:47:32Z"}
''',
    "https://index.crates.io/th/in/thin-rust-alloc-probe": b'''\
{"name":"thin-rust-alloc-probe","vers":"0.1.0","deps":[],"cksum":"86d2d6a707e02169284e4df712ce6057b0084454613b61f8707dd89af2954dfe","features":{},"yanked":false,"rust_version":"1.98","pubtime":"2026-12-24T23:54:34Z"}
''',
}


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
            "raf.ttl": f'# {header}VERSION "1.2"\n'.encode(),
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
            f'[package]\n{package}license = "{CODE}"\nrust-version = "1.101.0"\n'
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

    def test_only_the_reviewed_root_provider_definition_ships(self):
        """The provider definition does not open the archive to arbitrary data."""
        data = self.files["raf.ttl"]
        self.review["files"].pop("raf.ttl")
        with self.assertRaisesRegex(SystemExit, "raf.ttl"):
            self.verify()
        for name in ("raf.ttl", "other.ttl"):
            self.files[name] = data
            self.review["files"][name] = hashlib.sha256(data).hexdigest()
        with self.assertRaisesRegex(SystemExit, "unexpected file type"):
            self.verify()

    def carry_tables(self, tables):
        """Turn the sample into the archive of a crate with Unicode tables."""
        for path in tables:
            self.files[path] = f"// SPDX-License-Identifier: {TABLES}\n".encode()
            self.review["files"][path] = hashlib.sha256(self.files[path]).hexdigest()
        self.files["LICENSE-UNICODE"] = Path("LICENSES/Unicode-3.0.txt").read_bytes()
        manifest = self.files["Cargo.toml"].decode()
        self.files["Cargo.toml"] = manifest.replace(CODE, TABLES).encode()
        self.review |= {
            "license": TABLES,
            "generated": dict.fromkeys(tables, "Unicode data"),
            "data": {"tools/unicode/a.txt": "0" * 64},
        }

    def test_a_crate_with_unicode_tables_ships_their_terms(self):
        tables = ("src/tables.rs",)
        with patch.dict("provenance.UNICODE_TABLES", {self.name: tables}):
            with self.assertRaisesRegex(SystemExit, "wrong package, version or license"):
                self.verify()
            self.carry_tables(tables)
            self.verify()
            text = self.files.pop("LICENSE-UNICODE")
            with self.assertRaisesRegex(SystemExit, "LICENSE-UNICODE: missing or changed"):
                self.verify()
            self.files["LICENSE-UNICODE"] = text
            for field in ("data", "generated"):
                with self.subTest(field=field):
                    saved, self.review[field] = self.review[field], {}
                    with self.assertRaisesRegex(SystemExit, "records its data files"):
                        self.verify()
                    self.review[field] = saved
            path = tables[0]
            self.files[path] = f"// SPDX-License-Identifier: {CODE}\n".encode()
            self.review["files"][path] = hashlib.sha256(self.files[path]).hexdigest()
            with self.assertRaisesRegex(SystemExit, "tables.rs: expected one SPDX header"):
                self.verify()

    def test_no_other_crate_takes_the_terms_of_unicode_tables(self):
        self.carry_tables(("src/tables.rs",))
        with self.assertRaisesRegex(SystemExit, "wrong package, version or license"):
            self.verify()
        self.review["license"] = CODE
        with self.assertRaisesRegex(SystemExit, "records its data files"):
            self.verify()
        del self.review["data"]
        with self.assertRaisesRegex(SystemExit, "incorrect packaged identity, license"):
            self.verify()

    def test_tracked_data_matches_an_inventory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for folder in ("provenance", "tools/unicode"):
                (root / folder).mkdir(parents=True)
            name = "tools/unicode/a.txt"
            record = root / "provenance/a.json"
            record.write_text(json.dumps({"data": {name: hashlib.sha256(b"a").hexdigest()}}))
            (root / name).write_bytes(b"a")
            self.assertEqual(set(verify_data(root)), {name})
            (root / "tools/unicode/ignored").write_bytes(b"")
            self.assertEqual(set(verify_data(root, [root / name])), {name})
            (root / "tools/unicode/ignored").unlink()
            (root / name).write_bytes(b"b")
            with self.assertRaisesRegex(SystemExit, "missing or differs"):
                verify_data(root)
            for other in ("provenance/a.json", "tools/unicode/../a.txt"):
                record.write_text(json.dumps({"data": {other: "0" * 64}}))
                with self.assertRaisesRegex(SystemExit, "is not in tools/unicode"):
                    verify_data(root)
            record.write_text("{}")
            with self.assertRaisesRegex(SystemExit, "no inventory records"):
                verify_data(root)

    def test_a_release_needs_the_archive_of_its_rehearsal(self):
        self.verify()
        built = hashlib.sha256(self.archive.read_bytes()).hexdigest()
        verify_rehearsed(self.archive, built)
        other = hashlib.sha256(b"another commit").hexdigest()
        with self.assertRaisesRegex(SystemExit, f"{built} and the rehearsal gave"):
            verify_rehearsed(self.archive, other)

    def test_the_command_refuses_a_publication_without_its_rehearsed_digest(self):
        built = hashlib.sha256(b"an archive").hexdigest()
        for arguments, refusal in (
            (["--publish"], "needs --rehearsed"),
            (["--publish", "--rehearsed", ""], "64 lowercase"),
            (["--publish", "--rehearsed", built.upper()], "64 lowercase"),
            (["--publish", "--rehearsed", f" {built}"], "64 lowercase"),
            (["--rehearsed", built], "needs --archive or --publish"),
        ):
            with self.subTest(arguments), self.assertRaisesRegex(SystemExit, refusal):
                main(["--crate", self.name, *arguments])

    def test_the_command_compares_the_archive_with_the_rehearsed_digest(self):
        self.verify()
        built = hashlib.sha256(self.archive.read_bytes()).hexdigest()
        other = hashlib.sha256(b"another commit").hexdigest()
        with (
            patch("release.workspace", return_value=self.packages),
            patch("release.identity", return_value=self.archive.stem),
            patch("release.inventory", return_value=({}, {})),
            patch("release.verify_archive"),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            arguments = ["--crate", self.name, "--archive", str(self.archive)]
            main([*arguments, "--rehearsed", built])
            with self.assertRaisesRegex(SystemExit, "the rehearsal gave"):
                main([*arguments, "--rehearsed", other])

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

    def test_a_failed_read_after_an_upload_counts_as_one_attempt(self):
        self.archive.write_bytes(b"built")
        built = {"vers": "1.0.0", "cksum": hashlib.sha256(b"built").hexdigest()}
        served = self.registry(built)("https://index.crates.io/th/in/thin-rust-sample")
        busy = urllib.error.HTTPError("url", 503, "busy", {}, None)

        def wait(*answers):
            answers = [io.BytesIO(a) if isinstance(a, bytes) else a for a in answers]
            with (
                patch("urllib.request.urlopen", side_effect=answers) as read,
                contextlib.redirect_stderr(io.StringIO()),
            ):
                try:
                    verify_served(self.name, "1.0.0", self.archive, attempts=3, pause=0)
                finally:
                    self.assertEqual(read.call_count, len(answers))

        wait(busy, TimeoutError("timed out"), served)
        wait(b"<html>busy</html>", served)
        with self.assertRaisesRegex(SystemExit, "cannot read .*503"):
            wait(b"", b"", busy)

    def test_only_an_unknown_crate_reads_as_absent(self):
        def answer(code):
            error = urllib.error.HTTPError("url", code, "", {}, None)
            return patch("urllib.request.urlopen", side_effect=error)

        with answer(404):
            self.assertEqual(fetch("https://index.crates.io/th/in/x"), b"")
        with answer(503), self.assertRaisesRegex(SystemExit, "Error 503"):
            published(self.name, fetch)

    def test_an_unreadable_registry_answer_names_the_crate_the_url_and_the_cause(self):
        url = "https://index.crates.io/th/in/thin-rust-sample"
        refused = urllib.error.URLError(ConnectionRefusedError(111, "refused"))
        for error, cause in (
            (refused, "refused"),
            (TimeoutError("timed out"), "timed out"),
            (http.client.IncompleteRead(b"{"), "IncompleteRead"),
        ):
            with (
                self.subTest(cause),
                patch("urllib.request.urlopen", side_effect=error),
                self.assertRaisesRegex(
                    SystemExit, f"^{self.name}: cannot read {url}: .*{cause}"
                ),
            ):
                published(self.name, fetch)
        for body in (b"<html>busy</html>", b'{"vers":"1.0.0","cks', b'{"errors":[]}'):
            with (
                self.subTest(body),
                patch("urllib.request.urlopen", return_value=io.BytesIO(body)),
                self.assertRaisesRegex(
                    SystemExit, f"^{self.name}: {url} did not answer .*Error"
                ),
            ):
                published(self.name, fetch)

    def limit(self, dependencies, manifest=(), **versions):
        held = {"error": "0.1.0", "alloc-probe": "0.1.0"} | versions
        packages = {f"thin-rust-{key}": {"version": v} for key, v in held.items()}
        packages[self.name] = {"dependencies": [{"name": dep} for dep in manifest]}
        return cutoff(self.name, packages, dependencies, INDEX.__getitem__)

    def test_the_cutoff_admits_the_newest_named_version_and_nothing_later(self):
        probe = {"thin-rust-alloc-probe": PROBE}
        both = {"thin-rust-error": ERROR} | probe
        self.assertEqual(
            self.limit(probe), datetime(2026, 12, 24, 23, 54, 35, tzinfo=UTC)
        )
        self.assertEqual(
            self.limit(both), datetime(2026, 12, 25, 2, 47, 33, tzinfo=UTC)
        )
        self.assertIsNone(self.limit({}))

    def test_a_cutoff_needs_every_dependency_of_the_manifest_in_the_inventory(self):
        manifest = ("thin-rust-alloc-probe", "thin-rust-error")
        both = {"thin-rust-error": ERROR, "thin-rust-alloc-probe": PROBE}
        self.assertIsNotNone(self.limit(both, manifest))
        for dependencies, missing in (
            ({}, "thin-rust-alloc-probe, thin-rust-error"),
            ({"thin-rust-alloc-probe": PROBE}, "thin-rust-error"),
        ):
            with (
                self.subTest(missing),
                self.assertRaisesRegex(SystemExit, f"{self.name} lacks .*: {missing}$"),
            ):
                self.limit(dependencies, manifest)

    def test_cargo_reads_the_cutoff_as_an_age(self):
        limit = datetime(2026, 12, 25, 2, 47, 33, tzinfo=UTC)
        later = limit + timedelta(hours=1, milliseconds=900)
        self.assertEqual(publish_age(limit, later), "3600 seconds")
        self.assertEqual(publish_age(limit, limit - timedelta(seconds=5)), "0 seconds")
        self.assertEqual(publish_age(None, later), "0")

    def test_a_cutoff_needs_the_served_version_that_the_workspace_holds(self):
        with self.assertRaisesRegex(SystemExit, "thin-rust-error 0.1.1, .* lacks"):
            self.limit({"thin-rust-error": ERROR}, error="0.1.1")
        with self.assertRaisesRegex(SystemExit, "thin-rust-error 0.0.0, .* yanked"):
            self.limit({"thin-rust-error": ERROR}, error="0.0.0")
        with self.assertRaisesRegex(SystemExit, f"error 0.1.0, .* serves: {ERROR}"):
            self.limit({"thin-rust-error": PROBE})

    def test_a_version_without_a_publication_time_gives_no_cutoff(self):
        url = "https://index.crates.io/th/in/thin-rust-error"
        lines = [json.loads(line) for line in INDEX[url].splitlines()]
        del lines[1]["pubtime"]
        untimed = {url: "\n".join(map(json.dumps, lines)).encode()}
        with (
            patch.dict(INDEX, untimed),
            self.assertRaisesRegex(
                SystemExit, "thin-rust-error 0.1.0, .* no publication time"
            ),
        ):
            self.limit({"thin-rust-error": ERROR})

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

    def lock_other(self, version, held="1.0.0"):
        self.packages["thin-rust-other"] = {"version": held}
        self.review["dependencies"]["thin-rust-other"] = "0" * 64
        self.files["Cargo.lock"] += (
            f'[[package]]\nname = "thin-rust-other"\nversion = "{version}"\n'
            'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
            f'checksum = "{"1" * 64}"\n'
        ).encode()

    def test_a_newer_locked_version_needs_the_cutoff_or_the_inventory(self):
        self.lock_other("1.0.10", held="1.0.9")
        with self.assertRaisesRegex(
            SystemExit,
            "thin-rust-other: .* holds 1.0.9; package under .* --cutoff"
            " .* admits 1.0.10, .* inventory .* need 1.0.10",
        ):
            self.verify()

    def test_an_older_locked_version_needs_the_publication_of_the_held_one(self):
        self.lock_other("1.0.9", held="1.0.10")
        with self.assertRaisesRegex(
            SystemExit, "holds 1.0.10; publish thin-rust-other 1.0.10 before"
        ):
            self.verify()

    def test_registry_package_with_unreviewed_bytes(self):
        self.lock_other("1.0.0")
        with self.assertRaisesRegex(SystemExit, "packaged checksum"):
            self.verify()

    def test_an_archive_refuses_a_null_checksum_on_both_sides(self):
        # A null inventory checksum is valid for a checkout only. An archive whose
        # lock omits the checksum must not pass against that null.
        self.lock_other("1.0.0")
        self.review["dependencies"]["thin-rust-other"] = None
        self.files["Cargo.lock"] = self.files["Cargo.lock"].replace(
            f'checksum = "{"1" * 64}"\n'.encode(), b""
        )
        with self.assertRaisesRegex(SystemExit, "thin-rust-other: packaged checksum"):
            self.verify()

    def test_external_build_dependency_on_another_target(self):
        self.files["Cargo.toml"] += (
            b'[target."cfg(windows)".build-dependencies]\nextra = {version="1"}\n'
        )
        with self.assertRaisesRegex(SystemExit, "unexpected packaged dependency"):
            self.verify()


class DependencyGate(unittest.TestCase):
    """The inventory of an unreleased crate names exactly its locked dependencies."""

    def packages(self):
        def pkg(name, version, deps=()):
            return {
                "name": name,
                "version": version,
                "dependencies": [{"name": d, "kind": k, "optional": o} for d, k, o in deps],
            }

        return {
            "thin-rust-root": pkg(
                "thin-rust-root",
                "0.2.0",
                [("thin-rust-leaf", None, False), ("thin-rust-test", "dev", False)],
            ),
            "thin-rust-leaf": pkg("thin-rust-leaf", "0.1.0", [("thin-rust-deep", None, False)]),
            "thin-rust-deep": pkg("thin-rust-deep", "0.1.0"),
            "thin-rust-test": pkg("thin-rust-test", "0.1.0", [("thin-rust-hidden", "dev", False)]),
            "thin-rust-hidden": pkg("thin-rust-hidden", "0.1.0"),
        }

    def check(self, dependencies, releases=None):
        packages = self.packages()

        def inventory_of(_path, pkg, **_):
            # Every other crate has a correct inventory, so only the root can fail.
            if pkg["name"] == "thin-rust-root":
                return None, dependencies
            return None, {name: None for name in locked_names(packages, pkg["name"])}

        with patch("provenance.inventory", side_effect=inventory_of):
            verify_dependencies(packages, releases or {}, records=Path("."))

    def test_the_lock_holds_the_root_dev_dependencies_and_no_dependency_dev_dependency(self):
        names = locked_names(self.packages(), "thin-rust-root")
        self.assertEqual(names, {"thin-rust-leaf", "thin-rust-deep", "thin-rust-test"})

    def test_a_missing_or_extra_dependency_is_refused(self):
        full = {"thin-rust-leaf": None, "thin-rust-deep": None, "thin-rust-test": None}
        self.check(full)
        with self.assertRaisesRegex(SystemExit, "lack \\['thin-rust-deep'\\]"):
            self.check({"thin-rust-leaf": None, "thin-rust-test": None})
        with self.assertRaisesRegex(SystemExit, "out of the lock file"):
            self.check({**full, "thin-rust-hidden": None})

    def test_a_checksum_of_a_recorded_release_must_match_it(self):
        good = "a" * 64
        releases = {"thin-rust-leaf": {"version": "0.1.0", "sha256": good}}
        self.check({"thin-rust-leaf": good, "thin-rust-deep": None, "thin-rust-test": None}, releases)
        with self.assertRaisesRegex(SystemExit, "thin-rust-leaf 0.1.0 has checksum"):
            self.check(
                {"thin-rust-leaf": "b" * 64, "thin-rust-deep": None, "thin-rust-test": None},
                releases,
            )

    def test_a_released_crate_keeps_its_inventory(self):
        packages = self.packages()
        releases = {"thin-rust-root": {"version": "0.2.0", "sha256": "c" * 64}}
        read = []

        def inventory_of(_path, pkg, **_):
            read.append(pkg["name"])
            return None, {name: None for name in locked_names(packages, pkg["name"])}

        with patch("provenance.inventory", side_effect=inventory_of):
            verify_dependencies(packages, releases, records=Path("."))
        self.assertNotIn("thin-rust-root", read)
        self.assertIn("thin-rust-leaf", read)
