# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the choice of the CI jobs and the verdict on their results."""

import contextlib
import io
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import plan
from check import KERNELS

ARM = {"thin-rust-block", "thin-rust-hex"}
WINDOWS = {"thin-rust-args", "thin-rust-stack"}
MACOS = {"thin-rust-stack"}
PLATFORMS = {"arm", "windows", "macos"}


class Groups(unittest.TestCase):
    def due(self, *paths, main=False):
        groups = plan.plan(list(paths), ARM, WINDOWS, MACOS, main)
        return {name for name, due in groups.items() if due}

    def test_documents_alone_build_nothing_on_any_event(self):
        documents = (
            "README.md",
            "docs/contracts/error.md",
            "docs/social-preview.png",
            "crates/thin-rust-hex/OPTIMIZATIONS.md",
            "provenance/thin-rust-hex.json",
            ".github/ISSUE_TEMPLATE/bug.yml",
        )
        for main in (False, True):
            self.assertEqual(self.due(*documents, main=main), {"documents"})
            self.assertEqual(self.due(main=main), set())

    def test_a_file_that_a_build_may_read_is_no_document(self):
        for path in (
            "docs/composition.md",
            "crates/thin-rust-mix/README.md",
            "crates/thin-rust-mix/tests/case.md",
            "LICENSE-MIT",
            "tools/plan.py",
            "new-file",
        ):
            with self.subTest(path):
                self.assertEqual(self.due("README.md", path), {"rust"})

    def test_a_pull_request_starts_only_the_platforms_that_it_touches(self):
        self.assertEqual(self.due("crates/thin-rust-mix/src/lib.rs"), {"rust"})
        for name in ARM:
            self.assertEqual(self.due(f"crates/{name}/src/lib.rs"), {"rust", "arm"})
        self.assertEqual(
            self.due("crates/thin-rust-args/src/parse.rs"), {"rust", "windows"}
        )
        self.assertEqual(
            self.due("crates/thin-rust-stack/src/lib.rs"), {"rust", "windows", "macos"}
        )

    def test_a_file_that_every_platform_uses_starts_every_platform(self):
        for path in (
            ".github/workflows/rust.yml",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
        ):
            with self.subTest(path):
                self.assertEqual(self.due(path), {"rust"} | PLATFORMS)
        self.assertEqual(self.due("crates/thin-rust-mix/Cargo.toml"), {"rust"})

    def test_main_runs_every_platform_for_a_change_to_rust(self):
        self.assertEqual(
            self.due("crates/thin-rust-mix/src/lib.rs", main=True),
            {"rust"} | PLATFORMS,
        )

    def test_code_for_a_platform_is_found_in_a_condition_alone(self):
        with tempfile.TemporaryDirectory() as root:
            for name, source in (
                ("a", "#[cfg(windows)]\nfn a() {}\n"),
                ("b", "#[cfg(not(any(unix,\n    windows)))]\nfn b() {}\n"),
                ("c", "fn c() -> bool { cfg!(windows) }\n"),
                ("d", '#[cfg(target_os = "windows")]\nfn d() {}\n'),
                ("e", "#[cfg(test)]\nfn windows() {}\nfn macos() {}\n"),
                ("f", '#[cfg(any(unix,\n    target_os = "macos"))]\nfn f() {}\n'),
            ):
                path = Path(root) / "crates" / name / "src/lib.rs"
                path.parent.mkdir(parents=True)
                path.write_text(source)
            self.assertEqual(
                plan.platform_crates(Path(root), "windows"), {"a", "b", "c", "d"}
            )
            self.assertEqual(plan.platform_crates(Path(root), "macos"), {"f"})

    def test_the_macos_job_tests_each_crate_with_code_for_it(self):
        text = Path(plan.WORKFLOW).read_text(encoding="utf-8")
        job = re.search(r"^  macos:\n((?:(?:    .*)?\n)+)", text, re.MULTILINE)[1]
        tested = set(re.findall(r"-p (thin-rust-[a-z0-9-]+)", job))
        self.assertEqual(tested, plan.platform_crates(Path.cwd(), "macos"))

    def test_the_arm_job_covers_every_kernel_and_what_the_kernels_feed(self):
        crates = plan.arm_crates(Path.cwd())
        self.assertLessEqual(KERNELS.keys(), crates)
        self.assertLessEqual({"thin-rust-block", "thin-rust-deflate"}, crates)
        self.assertNotIn("thin-rust-args", crates)
        for name in crates:
            self.assertTrue(Path("crates", name, "Cargo.toml").is_file(), name)


class ChangedPaths(unittest.TestCase):
    def test_a_merge_and_a_push_are_read_against_their_base(self):
        with tempfile.TemporaryDirectory() as root:
            # A throwaway repository, isolated so that neither the checkout that a
            # hook names nor the settings of the host affect the result.
            clean = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
            clean |= {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}

            def git(*args):
                user = ["-c", "user.name=Test", "-c", "user.email=test@example.org"]
                command = ["git", "-C", root, *user, *args]
                return subprocess.check_output(command, env=clean, text=True).strip()

            def commit(name):
                Path(root, name).write_text(name)
                git("add", name)
                git("commit", "-qm", name)

            git("init", "-qb", "main")
            commit("old.rs")
            git("checkout", "-qb", "topic")
            git("mv", "old.rs", "new.md")
            git("commit", "-qm", "move")
            git("checkout", "-q", "main")
            before = git("rev-parse", "HEAD")
            commit("main.rs")
            git("merge", "-q", "--no-ff", "-m", "merge", "topic")
            here = Path.cwd()
            os.chdir(root)
            try:
                with patch.dict(os.environ, clean, clear=True):
                    merge = plan.changed("pull_request", "")
                    push = plan.changed("push", before)
            finally:
                os.chdir(here)
        self.assertEqual(sorted(merge), ["new.md", "old.rs"])
        self.assertEqual(sorted(push), ["main.rs", "new.md", "old.rs"])


class Release(unittest.TestCase):
    def test_a_release_runs_every_platform(self):
        out = io.StringIO()
        with (
            patch.dict(os.environ, GITHUB_EVENT_NAME="workflow_dispatch"),
            patch("sys.argv", ["plan.py"]),
            contextlib.redirect_stdout(out),
            contextlib.redirect_stderr(io.StringIO()),
        ):
            plan.main()
        self.assertEqual(
            set(out.getvalue().split()),
            {"rust=true", "arm=true", "windows=true", "macos=true", "documents=false"},
        )


class Verdict(unittest.TestCase):
    def needs(self, due=(), **results):
        outputs = {g: "true" if g in due else "false" for g in set(plan.GATES.values())}
        jobs = {
            name: {"result": "success" if group in due else "skipped"}
            for name, group in plan.GATES.items()
        }
        jobs["plan"] = {"result": "success", "outputs": outputs}
        for name, result in results.items():
            jobs[name] = jobs[name] | {"result": result}
        return jobs

    def test_a_job_skipped_by_its_group_passes(self):
        for due in ((), ("documents",), ("rust",), ("rust", *PLATFORMS)):
            with self.subTest(due):
                plan.judge(self.needs(due))

    def test_any_other_skip_failure_or_cancellation_is_refused(self):
        for result in ("skipped", "failure", "cancelled"):
            for name in ("linux", "arm"):
                with (
                    self.subTest(name, result=result),
                    self.assertRaisesRegex(SystemExit, f"^{name}: {result}"),
                ):
                    plan.judge(self.needs(("rust", "arm"), **{name: result}))
            if result != "skipped":
                for name in ("windows", "macos"):
                    with self.assertRaisesRegex(SystemExit, f"^{name}: {result}"):
                        plan.judge(self.needs(("rust",), **{name: result}))

    def test_a_plan_without_an_answer_is_refused(self):
        for result in ("failure", "cancelled", "skipped"):
            with self.subTest(result), self.assertRaisesRegex(SystemExit, "^plan: "):
                plan.judge(self.needs((), plan=result))
        blank = self.needs()
        blank["plan"]["outputs"]["rust"] = ""
        with self.assertRaisesRegex(SystemExit, "unknown answer"):
            plan.judge(blank)

    def test_the_workflow_gates_and_judges_every_job(self):
        text = Path(plan.WORKFLOW).read_text(encoding="utf-8")
        parts = re.split(r"^  ([a-z][\w-]*):\n", text.partition("\njobs:\n")[2], flags=re.M)
        jobs = dict(zip(parts[1::2], parts[2::2]))
        judged = re.search(r"^    needs: \[(.+)\]$", jobs.pop("check"), re.M)[1]
        self.assertEqual(set(judged.split(", ")), jobs.keys())
        del jobs["plan"]
        gates = {
            name: re.search(
                r"^    if: needs\.plan\.outputs\.(\w+) == 'true'$", body, re.M
            )[1]
            for name, body in jobs.items()
        }
        self.assertEqual(gates, plan.GATES)


if __name__ == "__main__":
    unittest.main()
