# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Run the suites of thin-rust-testkit, and those built on it, on WebAssembly in Node.js.

The runner is observed first. It must fail a panicking case, a refused option,
a sealed host read and a module that reports nothing, and it must pass the
neighbor of each, since a runner that always succeeded would prove nothing.
"""

import json
import os
import re
import subprocess
import tempfile
from pathlib import Path

from provenance import require

CRATE = "thin-rust-testkit"
TARGET = "wasm32-unknown-unknown"
RUNNER = Path(__file__).with_name("wasm-test-runner.mjs").resolve()
HOST_SCRIPT = RUNNER.with_name("wasm-test-host.mjs")

# The test targets that end in harness_main!. The others start child processes,
# use files or threads, and run on a native host alone.
SUITES = (
    "bench",
    "choices",
    "error_capture",
    "exact",
    "harness_arguments",
    "prop",
    "rng",
    "scalars",
    "seeds",
    "string",
    "text",
    "vectors",
)

# The features that a suite above needs.
FEATURES = ("regex",)

# The suites of other crates that run through the harness of the testkit.
OTHER_SUITES = (("thin-rust-cbor", "cases"), ("thin-rust-stack", "on_stack"))

HARNESS = f"{CRATE}-harness-fixture"
PRINT = f"{CRATE}-harness-print-fixture"
HOST = f"{CRATE}-wasm-host-fixture"
NO_MODULE = b"\0asm\1\0\0\0"  # The smallest module: it runs and reports nothing.

LISTED = """alpha_passes: test
beta_passes: test
delta_panics: test
epsilon_is_ignored: test
gamma_passes: test

5 tests, 0 benchmarks
"""


def tally(result, passed, failed, filtered):
    return (
        f"test result: {result}. {passed} passed; {failed} failed; 0 ignored;"
        f" 0 measured; {filtered} filtered out; finished in "
    )


OTHERS = 10  # The cases of the host fixture without the one that a run names.
SEQUENCE = "(hex, for Choices::from_hex): "


def sealed(case, source):
    """A read inside the seal fails by the name of the source."""
    shown = [f"test {case} ... FAILED", f"{source} is sealed", tally("FAILED", 0, 1, OTHERS)]
    return (HOST, ["--exact", case], 101, shown, [])


def unsealed(case):
    return (HOST, ["--exact", case], 0, [f"test {case} ... ok", tally("ok", 1, 0, OTHERS)], [])


# A run on arguments that are longer than an operating system passes to a process.
# It takes the file URL of the host, the module, the arguments as an expression and
# a statement that may change the host.
LONG = """
import { readFileSync } from "node:fs";
const [url, file] = process.argv.slice(1);
const { createHost } = await import(url);
let instance;
const host = createHost({ args: %s, memory: () => instance.exports.memory });
const module = new WebAssembly.Module(readFileSync(file));
%s
process.exitCode = host.run(() => {
  instance = new WebAssembly.Instance(module, host.imports);
  instance.exports.main(0, 0);
});
const used = instance.exports.memory.buffer.byteLength;
if (used > 1 << 23) console.log(`the module holds ${used} bytes of memory`);
"""

# A host that counts more arguments than the module admits. All are empty.
COUNTS = "Object.assign(host.imports.thin_rust_testkit_host, { argCount: () => %d, arg: () => 0 });"
HOLDS = "the module holds"

# Arguments, change of the host, exit status, text that the output has and text it
# lacks.
LIMITS = (
    # A host without incremental reporting still gets the entire pending report.
    (
        '["--show-output", "--quiet", "--color=never"]',
        "host.imports.thin_rust_testkit_host.envVar = () => 0xffffffff;",
        101,
        ["..F\nsuccesses:\n\nsuccesses:\n    alpha_passes\n    beta_passes\n",
         "the planted failure", tally("FAILED", 2, 1, 0)],
        ["gamma_passes"],
    ),
    ("[]", COUNTS % 2, 101, [tally("FAILED", 2, 1, 0)], [HOLDS]),
    ("[]", COUNTS % (2**20 + 1), 101, ["the host counts 1048577 arguments"], ["running ", HOLDS]),
    ("[]", COUNTS % (2**32 - 1), 101, ["the host counts 4294967295 arguments"], ["running ", HOLDS]),
    ('["x".repeat((1 << 20) - 1)]', "", 0, [tally("ok", 0, 0, 5)], []),
    ('["x".repeat(1 << 20)]', "", 101, ["the arguments have more than 1048576"], ["running "]),
    ('["x".repeat((1 << 20) + 1)]', "", 101, ["for an argument, more than 1048576"], ["running "]),
    ('Array(3).fill("x".repeat(400000))', "", 101, ["the arguments have more than 1048576"], ["running "]),
)

# Fixture, arguments, exit status, text that the output has and text it lacks.
OBSERVATIONS = (
    (
        f"{CRATE}-harness-serial-fixture",
        ["--show-output", "--color=never"],
        101,
        [
            "successes:\n    alpha_passes\n",
            "---- earlier_error stdout ----\nfirst message\n---- delta_panics stdout ----",
            "the planted serial failure",
            "failures:\n    delta_panics\n    earlier_error\n",
            tally("FAILED", 1, 2, 0),
        ],
        ["ignored case ran", "inner_pass"],
    ),
    (
        HARNESS,
        [],
        101,
        [
            "test alpha_passes ... ok",
            "test delta_panics ... FAILED",
            "---- delta_panics stdout ----",
            "thread 'delta_panics' panicked at ",
            "the planted failure",
            "note: 2 cases not run: a panic ends a wasm32 run at the case that panicked",
            tally("FAILED", 2, 1, 0),
        ],
        ["gamma_passes ... ok"],
    ),
    (
        HARNESS,
        ["--show-output", "--quiet", "--color=never"],
        101,
        [
            "..F\nsuccesses:\n\nsuccesses:\n    alpha_passes\n    beta_passes\n",
            "---- delta_panics stdout ----\n",
            "the planted failure",
            tally("FAILED", 2, 1, 0),
        ],
        ["gamma_passes"],
    ),
    (
        HARNESS,
        ["--exact", "alpha_passes"],
        0,
        ["test alpha_passes ... ok", tally("ok", 1, 0, 4)],
        [],
    ),
    (HARNESS, ["--list"], 0, [LISTED], []),
    # Longer than the first buffer of the module, so the host is asked twice.
    (HARNESS, ["é" * 300], 0, [tally("ok", 0, 0, 5)], []),
    (HARNESS, ["--no-such"], 101, ["error: Unrecognized option: 'no-such'"], ["running "]),
    (HARNESS, ["--test-threads=1", "alpha"], 0, [tally("ok", 1, 0, 4)], []),
    sealed("a_host_clock_read_inside_the_seal_fails", "Date.now"),
    sealed("a_host_entropy_read_inside_the_seal_fails", "Math.random"),
    sealed("a_host_clock_read_after_a_nested_seal_fails", "Date.now"),
    unsealed("a_host_clock_read_outside_the_seal_passes"),
    unsealed("a_host_entropy_read_outside_the_seal_passes"),
    unsealed("a_host_clock_read_after_the_seal_passes"),
    unsealed("the_seal_returns_the_computations_value_passes"),
    # The panic is final, so the report has the first failing input and its seed.
    (
        HOST,
        ["--exact", "a_property_that_panics_names_its_seed_fails"],
        101,
        [
            "the number was 381",
            "property `panics_above_nine` ended here, unshrunk",
            "choice sequence (hex, for Choices::from_hex): 017d\n",
            "seed: 0x0000000000000007; rerun the same cases with THIN_RUST_PROP_SEED=0x7\n",
            tally("FAILED", 0, 1, OTHERS),
        ],
        ["the run went on"],
    ),
    (
        HOST,
        ["--exact", "a_generator_that_panics_reports_no_earlier_input_fails"],
        101,
        [
            "passed with 381",
            "the generator drew 9",
            "property `generator` ended here: the generator of the next case panicked\nseed: ",
            tally("FAILED", 0, 1, OTHERS),
        ],
        [SEQUENCE, "the run went on"],
    ),
    (
        HOST,
        ["--exact", "a_panic_while_shrinking_keeps_the_failure_fails"],
        101,
        [
            "zero has no quotient\nproperty `shrinks` had failed before this panic: ",
            "the number was 381",
            f"the simplest failure so far {SEQUENCE}017d\nseed: ",
            tally("FAILED", 0, 1, OTHERS),
        ],
        ["the run went on"],
    ),
    (
        HOST,
        ["--exact", "a_panic_in_a_nested_property_reports_both_fails"],
        101,
        [
            "2000 bytes\nproperty `inner` ended here",
            f"{SEQUENCE}(2000 choices, too many to print)\nseed: 0x0000000000000008",
            "property `outer` ended here",
            f"{SEQUENCE}017d\nseed: 0x0000000000000007",
            tally("FAILED", 0, 1, OTHERS),
        ],
        ["the run went on"],
    ),
    (
        PRINT,
        [],
        0,
        [
            "print-fixture case=prints_through_print_line line=0",
            "print-fixture case=prints_more_through_print_line line=31",
            tally("ok", 2, 0, 0),
        ],
        [],
    ),
    (None, [], 101, ["never reported an exit status"], []),
)


def clean():
    """The environment without the variables that change what a suite does."""
    return {
        name: value
        for name, value in os.environ.items()
        if not name.startswith(("THIN_RUST_", "RUST_TEST_"))
    }


def check_run(label, status, output, expected, shown, hidden):
    """Hold one run to its exit status and its output."""
    require(
        status == expected,
        f"{label}: exit status {status}, expected {expected}. Output:\n{output}",
    )
    for text in shown:
        require(text in output, f"{label}: the output lacks {text!r}:\n{output}")
    for text in hidden:
        require(text not in output, f"{label}: the output has {text!r}:\n{output}")


def check_suite(label, status, output):
    """Hold a suite to at least one case, all of them passed."""
    require(status == 0, f"{label}: exit status {status}. Output:\n{output}")
    found = re.findall(r"^test result: ok\. (\d+) passed; 0 failed; 0 ignored;", output, re.M)
    require(
        len(found) == 1 and int(found[0]) > 0,
        f"{label}: expected one tally with a passed case. Output:\n{output}",
    )
    return int(found[0])


def execute(module, args):
    return node(RUNNER, module, *args)


def node(*args):
    run = subprocess.run(
        ["node", *args],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        env=clean(),
        check=False,
    )
    return run.returncode, run.stdout.decode()


def build(crate, suites, features=()):
    """Build the fixtures and the suites of a crate, and give the module of each by name.

    Cargo builds the binaries of a crate with its test targets. The option for
    them would build each as a test of its own, which lacks the main function.
    """
    command = ["cargo", "test", "--release", "--locked", "--no-run", "--package", crate]
    command += ["--target", TARGET, "--message-format", "json-render-diagnostics"]
    for suite in suites:
        command += ["--test", suite]
    for feature in features:
        command += ["--features", feature]
    built = subprocess.run(command, stdout=subprocess.PIPE, check=True)
    modules = {}
    for line in built.stdout.splitlines():
        message = json.loads(line)
        if message["reason"] == "compiler-artifact" and message["executable"]:
            modules[message["target"]["name"]] = message["executable"]
    return modules


def main():
    modules = build(CRATE, SUITES, FEATURES)
    with tempfile.TemporaryDirectory() as root:
        silent = Path(root) / "silent.wasm"
        silent.write_bytes(NO_MODULE)
        for fixture, args, expected, shown, hidden in OBSERVATIONS:
            label = " ".join([fixture or "a silent module", *args])[:120]
            status, output = execute(modules[fixture] if fixture else silent, args)
            check_run(label, status, output, expected, shown, hidden)
    for args, change, expected, shown, hidden in LIMITS:
        program = ["--input-type=module", "--eval", LONG % (args, change), HOST_SCRIPT.as_uri()]
        status, output = node(*program, modules[HARNESS])
        check_run(f"the arguments {args} {change}", status, output, expected, shown, hidden)
    cases = 0
    for suite in SUITES:
        cases += check_suite(suite, *execute(modules[suite], []))
    for crate, suite in OTHER_SUITES:
        module = build(crate, (suite,))[suite]
        cases += check_suite(f"{crate} {suite}", *execute(module, []))
    print(
        f"The WebAssembly test runner passed {len(OBSERVATIONS) + len(LIMITS)} observations,"
        f" and {cases} cases of {len(SUITES) + len(OTHER_SUITES)} suites passed on it."
    )


if __name__ == "__main__":
    main()
