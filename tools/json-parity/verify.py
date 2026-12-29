# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check the JSON parity cases against Python's json module as a black box.

Only the acceptance, the refusal and the byte offset of a syntax refusal are
compared with the oracle. Limit cases and the duplicate-member option have
the contract in cases.json as their only oracle, and are reported as such.
"""

import json
import sys
from pathlib import Path


def load(case):
    if "input_hex" in case:
        return bytes.fromhex(case["input_hex"])
    return case["input"].encode("utf-8")


def reject_constant(name):
    raise ValueError(f"constant {name} is not JSON")


def oracle(data):
    """Return (accepted, error_position, duplicate_members) from json."""
    duplicates = []

    def pairs(items):
        keys = [key for key, _ in items]
        if len(keys) != len(set(keys)):
            duplicates.append(keys)
        return dict(items)

    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError as error:
        return False, error.start, duplicates
    try:
        json.loads(text, object_pairs_hook=pairs, parse_constant=reject_constant)
    except json.JSONDecodeError as error:
        return False, error.pos, duplicates
    except ValueError:
        return False, 0, duplicates
    return True, None, duplicates


def main():
    path = Path(__file__).with_name("cases.json")
    cases = json.loads(path.read_text(encoding="utf-8"))["cases"]
    failures = []
    for case in cases:
        data = load(case)
        expect = case["expect"]
        accepted, position, duplicates = oracle(data)
        if case.get("oracle") == "contract":
            print(f"contract  {case['id']}")
            continue
        if "events" in expect:
            if not accepted:
                failures.append(f"{case['id']}: oracle refuses at {position}")
            elif case["id"] == "duplicate-keys-kept" and not duplicates:
                failures.append(f"{case['id']}: oracle sees no duplicate")
            else:
                print(f"accept    {case['id']}")
        elif accepted:
            failures.append(f"{case['id']}: oracle accepts, reader must refuse")
        elif position not in [expect["offset"], *expect.get("oracle_offsets", [])]:
            failures.append(
                f"{case['id']}: offset {expect['offset']} but oracle position {position}"
            )
        else:
            print(f"refuse    {case['id']} at {position}")
    for failure in failures:
        print("FAIL", failure)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
