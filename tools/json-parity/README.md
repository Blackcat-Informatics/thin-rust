<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# JSON parity cases

`cases.json` holds black-box cases for the JSON event reader: the events of
each accepted document, the refusal and byte offset of each rejected one, and
the caller limits and duplicate-member option with their refusals.

`verify.py` checks the cases with Python's standard `json` module as an
oracle. It compares acceptance, refusal and the offset of a syntax refusal. It
does not read the events, and it does not check the limit cases, which name
the contract as their only oracle.

Run `python3 -B tools/json-parity/verify.py`. It exits 1 on any mismatch.

## Location differences

For four syntax refusals, Python's `json` reports where the bad token starts,
and the case gives the first byte that cannot continue a valid prefix. Each
case keeps the contract offset in `expect.offset` and lists the oracle's
position in `expect.oracle_offsets`:

| Case | Contract offset | Oracle position |
| --- | ---: | ---: |
| `trailing-comma-object` | 7 | 6 |
| `trailing-comma-array` | 3 | 2 |
| `bare-dot` | 2 | 1 |
| `unterminated-string` | 2 | 0 |

## Parity status

The cases are not yet a claim of parity with any reader. Parity needs the
caller contract of `isotrip-value`, which the cases do not exercise yet. Run
them against the event reader only after the reader change is delivered.
