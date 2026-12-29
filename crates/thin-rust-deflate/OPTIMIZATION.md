<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-deflate

Decode successive gzip or DEFLATE records with bounded output.

Keep the output buffer and decoder across inputs. Call `reset` on the
`GzipDecoder` or `Inflater` before each new stream. Set an expansion limit and
send borrowed chunks to a fallible sink.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
