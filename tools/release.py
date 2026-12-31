# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Qualify one workspace library and compare its archive with crates.io. Never upload files."""

import argparse
import hashlib
import http.client
import json
import os
import re
import subprocess
import sys
import tarfile
import time
import tomllib
import urllib.error
import urllib.request
from datetime import UTC, datetime, timedelta
from pathlib import Path, PurePosixPath

from check import workspace
from provenance import (
    DOCS,
    inventory,
    package_license,
    package_texts,
    require,
    source_license,
    spdx,
)


def identity(packages, name, publish):
    require(name in packages, f"{name}: select an existing workspace library")
    version = packages[name]["version"]
    require(
        re.fullmatch(r"thin-rust-[a-z0-9]+(?:-[a-z0-9]+)*", name)
        and re.fullmatch(r"\d+\.\d+\.\d+", version),
        f"{name} {version}: expected a thin-rust library and a three-part version",
    )
    if publish:
        tag = f"refs/tags/{name}-v{version}"
        require(os.environ.get("GITHUB_REF") == tag, f"publication requires {tag}")
        subprocess.run(
            ["git", "merge-base", "--is-ancestor", "HEAD", "origin/main"], check=True
        )
    return f"{name}-{version}"


def order(version):
    """Return the three numbers of a version, which compare in release order."""
    return [int(part) for part in re.findall(r"\d+", version)[:3]]


def check_cargo(manifest, lock, packages, name, dependencies):
    pkg = manifest["package"]
    expected = packages[name]
    require(
        pkg["name"] == name
        and pkg["version"] == expected["version"]
        and pkg.get("license") == package_license(name)
        and pkg.get("rust-version") == "1.101.0",
        "incorrect packaged identity, license or Rust version",
    )
    for table in [manifest, *manifest.get("target", {}).values()]:
        for key in ("dependencies", "build-dependencies", "dev-dependencies"):
            for alias, dep in table.get(key, {}).items():
                require(
                    dep.get("package", alias) in packages
                    and not ({"git", "path", "registry"} & dep.keys()),
                    f"{alias}: unexpected packaged dependency",
                )
    seen = set()
    for dep in lock["package"]:
        key = dep["name"]
        require(key not in seen, f"{key}: duplicate package in archive lockfile")
        seen.add(key)
        require(key in packages, f"{key}: unreviewed dependency in packaged lockfile")
        locked, held = dep["version"], packages[key]["version"]
        if order(locked) < order(held):
            remedy = f"publish {key} {held} before {name}"
        else:
            remedy = (
                "package under the cutoff that --cutoff prints; if it admits"
                f" {locked}, the workspace and the inventory of {name} need {locked}"
            )
        require(
            locked == held,
            f"{key}: Cargo locked {locked} and the workspace holds {held}; {remedy}",
        )
        if key == name:
            require(
                "source" not in dep, f"{key}: expected the archive root in the lockfile"
            )
        else:
            require(
                dep.get("source")
                == "registry+https://github.com/rust-lang/crates.io-index",
                f"{key}: unexpected registry",
            )
            # A null inventory checksum is valid only for a checkout; an archive
            # needs the reviewed digest, so a null on both sides does not pass.
            require(
                key in dependencies
                and isinstance(dependencies[key], str)
                and dep.get("checksum") == dependencies[key],
                f"{key}: packaged checksum differs from the reviewed dependency",
            )
    require(
        seen == dependencies.keys() | {name} and name not in dependencies,
        "packaged dependency list differs from the reviewed inventory",
    )


def verify_rehearsed(archive, digest):
    """Require the archive that the rehearsal built.

    The archive records its commit, so an equal digest also shows that the
    release runs on the rehearsed commit.
    """
    built = hashlib.sha256(archive.read_bytes()).hexdigest()
    require(
        built == digest,
        f"the archive has the digest {built} and the rehearsal gave {digest};"
        " rehearse this commit and release with its digest",
    )


def verify_archive(archive, packages, name, files, dependencies):
    stem = identity(packages, name, False)
    require(archive.name == f"{stem}.crate", f"expected archive {stem}.crate")
    contents = {}
    with tarfile.open(archive, "r:gz") as tar:
        for entry in tar:
            path = PurePosixPath(entry.name)
            require(
                entry.isfile()
                and path.parts[0] == stem
                and ".." not in path.parts
                and str(path) == entry.name
                and len(path.parts) > 1,
                f"{entry.name}: unexpected archive entry",
            )
            relative = str(path.relative_to(stem))
            require(relative not in contents, f"{relative}: duplicate archive entry")
            contents[relative] = tar.extractfile(entry).read()

    if ".cargo_vcs_info.json" in contents:
        git = json.loads(contents.pop(".cargo_vcs_info.json"))["git"]
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        require(
            git["sha1"] == head and not git.get("dirty"),
            "archive source differs from HEAD",
        )
    require(
        "Cargo.toml" in contents and "Cargo.lock" in contents,
        "missing Cargo manifest or lockfile",
    )
    check_cargo(
        tomllib.loads(contents.pop("Cargo.toml").decode()),
        tomllib.loads(contents.pop("Cargo.lock").decode()),
        packages,
        name,
        dependencies,
    )
    for path, digest in package_texts(name).items():
        require(
            path in contents
            and hashlib.sha256(contents.pop(path)).hexdigest() == digest,
            f"{path}: missing or changed license text",
        )
    require(
        files.keys() == contents.keys(),
        f"archive differs from reviewed inventory: {sorted(files.keys() ^ contents.keys())}",
    )
    for path, data in contents.items():
        require(
            hashlib.sha256(data).hexdigest() == files[path],
            f"{path}: unreviewed contents",
        )
        require(
            path.endswith((".rs", ".md")) or path in ("Cargo.toml.orig", "raf.ttl"),
            f"{path}: unexpected file type in base crate",
        )
        spdx(path, data, DOCS if path.endswith(".md") else source_license(name, path))


def fetch(url):
    """Return what the registry answers, or nothing for a crate it does not know.

    Any other failure is raised, so an outage never reads as an absent version.
    """
    try:
        request = urllib.request.Request(url, headers={"User-Agent": "release-check"})
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.read()
    except urllib.error.HTTPError as error:
        if error.code != 404:
            raise
        return b""


class Unreadable(SystemExit):
    """A failed read of the index, which leaves every version unknown."""


def published(name, get):
    """Return the index entry of each version of a crate that crates.io lists.

    An answer that does not arrive whole or is no index raises `Unreadable`,
    which stops the run unless the caller reads again.
    """
    url = f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}"
    try:
        entries = [json.loads(line) for line in get(url).splitlines()]
        return {entry["vers"]: entry for entry in entries}
    except (OSError, http.client.HTTPException) as error:
        raise Unreadable(
            f"{name}: cannot read {url}: {error or type(error).__name__}; run again"
            " once crates.io answers"
        ) from error
    except (ValueError, KeyError, TypeError) as error:
        raise Unreadable(
            f"{name}: {url} did not answer with a crates.io index: {error!r}"
        ) from error


def cutoff(name, packages, dependencies, get=fetch):
    """Return the time just after the newest dependency version was published.

    Cargo then resolves the archive as if no later version existed. The versions
    are those of the workspace, with the checksums of the inventory, which must
    name every dependency of the manifest. A crate without dependencies has no
    cutoff.
    """
    direct = {dep["name"] for dep in packages[name]["dependencies"]}
    missing = sorted(direct - dependencies.keys())
    require(
        not missing,
        f"the inventory of {name} lacks dependencies of its manifest: {', '.join(missing)}",
    )
    times = []
    for dep, checksum in dependencies.items():
        require(dep in packages, f"{dep}: the inventory of {name} names no library")
        version = packages[dep]["version"]
        entry = published(dep, get).get(version)
        require(
            entry is not None,
            f"{name} needs {dep} {version}, which crates.io lacks; publish it first",
        )
        require(
            not entry["yanked"],
            f"{name} needs {dep} {version}, which is yanked on crates.io",
        )
        require(
            entry["cksum"] == checksum,
            f"{name} needs {dep} {version}, and its inventory lacks the checksum"
            f" that crates.io serves: {entry['cksum']}",
        )
        require(
            entry.get("pubtime"),
            f"{name} needs {dep} {version}, which has no publication time on crates.io",
        )
        times.append(datetime.fromisoformat(entry["pubtime"]))
    return max(times) + timedelta(seconds=1) if times else None


def publish_age(limit, now):
    """Return the cutoff as Cargo reads it, an age, where "0" admits every version."""
    if limit is None:
        return "0"
    return f"{max(0, int((now - limit).total_seconds()))} seconds"


def pending(name, version, archive, get=fetch):
    """Return whether crates.io lacks the version.

    A version it holds must be the built archive, so a repeated run passes
    over it and a released version never stands for other contents.
    """
    entry = published(name, get).get(version)
    if entry is None:
        return True
    require(not entry["yanked"], f"{name} {version} is yanked")
    require(
        entry["cksum"] == hashlib.sha256(archive.read_bytes()).hexdigest(),
        f"crates.io serves another archive as {name} {version}",
    )
    return False


def verify_served(name, version, archive, get=fetch, attempts=40, pause=15):
    """Wait until crates.io serves the version with the digest that was built.

    A failed read counts as one attempt, because the upload has succeeded.
    """
    for attempt in range(attempts):
        if attempt:
            time.sleep(pause)
        try:
            if not pending(name, version, archive, get):
                return
            failure = SystemExit(f"crates.io still lacks {name} {version}")
        except Unreadable as error:
            print(f"attempt {attempt + 1} of {attempts}: {error}", file=sys.stderr)
            failure = error
    raise failure


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crate", required=True)
    parser.add_argument(
        "--publish", action="store_true", help="require a release tag on main"
    )
    parser.add_argument(
        "--archive", type=Path, help="check a packaged crate against its inventory"
    )
    parser.add_argument(
        "--rehearsed",
        metavar="DIGEST",
        help="require the SHA-256 digest that the rehearsal gave for the archive;"
        " --publish needs it, and --archive compares it",
    )
    parser.add_argument(
        "--registry",
        choices=("pending", "verify"),
        help="with --archive, print whether crates.io lacks the version, or wait"
        " until it serves the archive",
    )
    parser.add_argument(
        "--cutoff",
        action="store_true",
        help="print the value of CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE for a Cargo"
        " command that starts now",
    )
    args = parser.parse_args(argv)
    require(args.archive or not args.registry, "--registry needs --archive")
    require(
        args.rehearsed is not None or not args.publish,
        "a publication needs --rehearsed, the archive digest of its rehearsal",
    )
    require(
        args.rehearsed is None or args.archive or args.publish,
        "--rehearsed needs --archive or --publish",
    )
    require(
        args.rehearsed is None or re.fullmatch(r"[0-9a-f]{64}", args.rehearsed),
        "the rehearsed digest is 64 lowercase hexadecimal digits",
    )
    packages = workspace()
    stem = identity(packages, args.crate, args.publish)
    files, dependencies = inventory(
        Path("provenance") / f"{args.crate}.json", packages[args.crate]
    )
    if args.cutoff:
        limit = cutoff(args.crate, packages, dependencies)
        shown = "none, no dependencies" if limit is None else limit.isoformat()
        print(f"{stem}: publication cutoff {shown}", file=sys.stderr)
        print(publish_age(limit, datetime.now(UTC)))
        return
    if args.archive:
        verify_archive(args.archive, packages, args.crate, files, dependencies)
        if args.rehearsed is not None:
            verify_rehearsed(args.archive, args.rehearsed)
    version = packages[args.crate]["version"]
    if args.registry == "pending":
        print("true" if pending(args.crate, version, args.archive) else "false")
        return
    if args.registry == "verify":
        verify_served(args.crate, version, args.archive)
    print(stem)


if __name__ == "__main__":
    main()
