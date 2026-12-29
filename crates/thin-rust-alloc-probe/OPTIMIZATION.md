<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-alloc-probe

Measure heap traffic across a call and its joined workers.

Prepare inputs before entering `try_measure_process`. Join workers before
returning and format the counters afterwards. A busy probe refuses to run the
closure. Treat that as a missing measurement.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
