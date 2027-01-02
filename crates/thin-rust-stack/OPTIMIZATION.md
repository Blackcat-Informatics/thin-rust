<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-stack

Set recursion limits and budget stack space for a deep traversal.

Check both depth and remaining stack space. On native hosts, wrap the entire
traversal in one `on_stack` or `on_stack_scoped` call if it needs a separate
stack. Each such call starts a thread. Use `on_stack_local` where the traversal or
its value is not `Send`, or where a thread costs too much: it maps a stack and runs
on the calling thread.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
