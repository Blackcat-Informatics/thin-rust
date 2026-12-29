<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# JSON parity cases

`cases.json` holds black-box cases for the JSON event reader: the events of
each accepted document, the refusal and byte offset of each rejected one, and
the caller limits and duplicate-member option with their refusals.

`verify.py` checks the cases with Python's standard `json` module as an
oracle. It compares acceptance, refusal and the offset of a syntax refusal. It
does not read the events, and it does not check the cases that name the
contract as their only oracle: the limit cases, the duplicate-member case and
the invalid UTF-8 case.

Run `python3 -B tools/json-parity/verify.py`. It exits 1 on any mismatch.

## Location differences

For six syntax refusals, Python's `json` reports the position where its parser
stopped, and the case gives the first byte that cannot continue a valid prefix.
Each case keeps the contract offset in `expect.offset` and lists the oracle's
position in `expect.oracle_offsets`:

| Case | Contract offset | Oracle position |
| --- | ---: | ---: |
| `trailing-comma-object` | 7 | 6 |
| `trailing-comma-array` | 3 | 2 |
| `bare-dot` | 2 | 1 |
| `unterminated-string` | 2 | 0 |
| `truncated-literal` | 3 | 0 |
| `bad-escape` | 2 | 1 |

## Parity status

The cases are not a claim of parity with any reader. The limit cases and the
duplicate-member case state a caller contract that the event reader does not
implement: it has no string-byte, value-count or unique-member option. Those
cases are reported as contract cases and are not run against the reader. The
syntax cases are checked by the reader's own tests, and parity with the caller
of `isotrip-value` is not claimed until that caller exercises them.
