<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-args

Reuse command validation and parsing storage across invocations.

Choose `parse_spec` for a single command line. For a service parsing the same
command repeatedly, call `Spec::prepare` once and reuse the workspace. Finish
reading borrowed results before the next parse.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
