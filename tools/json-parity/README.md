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
