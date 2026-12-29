<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-stack

Set recursion limits and budget stack space for a deep traversal.

Check both depth and remaining stack space. On native hosts, wrap the entire
traversal in one `on_stack` or `on_stack_scoped` call if it needs a separate
stack. Each such call starts a thread.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
