# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Choose the CI jobs that a change needs and judge their results.

Without an option, print one line for each group of paths, as a workflow reads
its outputs. With --results, read what each job did and fail unless each one
succeeded or was skipped by its group.
"""

import argparse
import json
import os
import re
import sys
from pathlib import Path

from check import git_files
from provenance import require

# The group that starts each job of the Rust workflow.
GATES = {
    "linux": "rust",
    "msrv": "rust",
    "arm": "arm",
    "windows": "windows",
    "macos": "macos",
    "documents": "documents",
}

# No build reads these files. The README.md of a crate is not among them,
# because its examples are tests, and neither is a license text, because a
# crate ships it.
DOCUMENTS = re.compile(
    r"[^/]+\.md|CITATION\.cff|docs/(?!composition\.md$).+|provenance/[^/]+\.json"
    r"|crates/[^/]+/OPTIMIZATIONS\.md"
    r"|\.github/(?:ISSUE_TEMPLATE/.+|[^/]+\.md)"
)
WORKFLOW = ".github/workflows/rust.yml"
# These files change what every platform builds or runs.
EVERYWHERE = {WORKFLOW, "Cargo.toml", "Cargo.lock", "rust-toolchain.toml"}
# A condition that names the platform, the word of its group.
PLATFORM = r"\bcfg\w*!?\s*\([^];{]*\b%s\b"


def arm_crates(root):
    """Return the crates that the Arm job of the workflow tests or measures."""
    text = (root / WORKFLOW).read_text(encoding="utf-8")
    job = re.search(r"^  arm:\n((?:(?:    .*)?\n)+)", text, re.MULTILINE)
    crates = set(re.findall(r"(?:-p |CRATE=)(thin-rust-[a-z0-9-]+)", job[1] if job else ""))
    require(crates, f"{WORKFLOW}: the job arm names no crate")
    return crates


def platform_crates(root, name):
    """Return the folder names of the crates with code of their own for a platform."""
    condition = re.compile(PLATFORM % name)
    return {
        path.relative_to(root).parts[1]
        for path in (root / "crates").rglob("*.rs")
        if condition.search(path.read_text(encoding="utf-8"))
    }


def plan(paths, arm, windows, macos, every_platform):
    """Return whether each group of paths is touched.

    A path that is no known document counts as Rust. Where every platform is
    due, a change to Rust starts them all. Otherwise a platform needs a change
    to one of its crates or to a file that every platform uses.
    """
    code = [path for path in paths if not DOCUMENTS.fullmatch(path)]
    crates = {path.split("/")[1] for path in code if path.startswith("crates/")}
    whole = bool(code) and (every_platform or not EVERYWHERE.isdisjoint(code))
    return {
        "rust": bool(code),
        "documents": bool(paths) and not code,
        "arm": whole or bool(crates & arm),
        "windows": whole or bool(crates & windows),
        "macos": whole or bool(crates & macos),
    }


def changed(event, before):
    """Return the paths that the event changes, under both names of a move.

    GitHub checks out a pull request as its merge into the base branch, so the
    first parent of that commit is the base.
    """
    base = {"pull_request": "HEAD^1", "push": before}[event]
    files = git_files("diff", "--name-only", "--no-renames", base, "HEAD")
    return [path.as_posix() for path in files]


def judge(needs):
    """Refuse a job that failed, was cancelled or was skipped though it was due."""
    jobs = dict(needs)
    planned = jobs.pop("plan", {})
    require(planned.get("result") == "success", "plan: the changed paths were not read")
    require(jobs.keys() == GATES.keys(), f"expected the results of {sorted(GATES)}")
    problems = []
    for name, job in sorted(jobs.items()):
        due = planned["outputs"][GATES[name]]
        require(due in ("true", "false"), f"plan: unknown answer for {name}: {due!r}")
        if job["result"] != ("success" if due == "true" else "skipped"):
            problems.append(f"{name}: {job['result']}, with {GATES[name]}={due}")
    require(not problems, "\n".join(problems))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--results", action="store_true", help="judge the jobs in the variable NEEDS"
    )
    if parser.parse_args().results:
        judge(json.loads(os.environ["NEEDS"]))
        return
    event = os.environ["GITHUB_EVENT_NAME"]
    if event in ("pull_request", "push"):
        paths = changed(event, os.environ["BEFORE"])
        root = Path.cwd()
        windows, macos = (platform_crates(root, name) for name in ("windows", "macos"))
        groups = plan(paths, arm_crates(root), windows, macos, event == "push")
    else:
        # A release checks its commit in full, whatever changed last.
        groups = plan([WORKFLOW], set(), set(), set(), True)
    for name, due in groups.items():
        print(f"{name}={'true' if due else 'false'}")
    print(groups, file=sys.stderr)


if __name__ == "__main__":
    main()
